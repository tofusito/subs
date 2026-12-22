import { useCallback, useEffect, useState } from "react";
import { api, Locked, pendingOf, type Decision, type Ev, type Overview, type Sub, type SubInput } from "./api";
import { Almanaque } from "./Almanaque";
import { Badge, Cross, Dialog, ICONS, Line, useSaved } from "./bits";
import { Pay } from "./Cobros";
import { Detail } from "./Detail";
import { Form, type Hint } from "./Form";
import { Gastado } from "./Gastado";
import { cadence, cap, eur, inkFor, longDate, MES, missing, soon, sum, ym } from "./lib";
import { Login } from "./Login";
import { Mosaico } from "./Mosaico";

type Open = { kind: "sub" | "edit"; id: number } | { kind: "new"; from?: Decision; hint?: Hint } | { kind: "decide"; id: number } | { kind: "pay"; id: number; day: string } | null;
type Call = [method: string, path: string, body?: unknown];
/** Para empezar con un toque: lo que suele tener casi todo el mundo, con su sector. */
const COMMON = { netflix: "ocio", spotify: "ocio", youtube: "ocio", playstation: "ocio", openai: "ia", icloud: "nube", movil: "movil", gym: "salud", seguro: "otros" };
type Done = { text: string; undo?: Call };

export function App() {
  const [data, setData] = useState<Overview | null>(null);
  const [error, setError] = useState("");
  const [locked, setLocked] = useState(false);
  const [view, setView] = useSaved("subs.vista", ["mosaico", "almanaque", "gastado"]);
  const [day, setDay] = useState("");
  const [off, setOff] = useState<Set<number>>(new Set());
  const [open, setOpen] = useState<Open>(null);
  const [done, setDone] = useState<Done | null>(null);

  const fail = useCallback((e: unknown) => (e instanceof Locked ? setLocked(true) : setError((e as Error).message)), []);
  const load = useCallback(async () => {
    try { setData(await api<Overview>("GET", "/overview")); setError(""); setLocked(false); } catch (e) { fail(e); }
  }, []);
  useEffect(() => {
    load();
    const seen = () => { if (document.visibilityState === "visible") load(); };
    document.addEventListener("visibilitychange", seen);
    return () => document.removeEventListener("visibilitychange", seen);
  }, [load]);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(null), done.undo ? 9000 : 4000);
    return () => clearTimeout(t);
  }, [done]);
  const close = () => setOpen(null);
  /** Guarda, vuelve a leer y lo confirma abajo. Si falla, se dice y nada se da por guardado. */
  const act = async ([method, path, body]: Call, then?: Done) => {
    close(); setDone(null);
    try { await api(method, path, body); await load(); setDone(then ?? null); } catch (e) { fail(e); }
  };

  const leave = async () => { try { await api("DELETE", "/session"); setData(null); setLocked(true); } catch (e) { fail(e); } };

  if (locked) return <Login onIn={load} />;
  const oops = error && <div className="toast err" role="alert"><span>{error}</span><button onClick={() => location.reload()}>Recargar</button><button className="x" aria-label="Cerrar" onClick={() => setError("")}><Cross /></button></div>;
  if (!data) return <div className="wrap"><header className="hd"><div className="g">Subs</div></header>{oops || <p className="wait">Cargando</p>}</div>;

  const byId = (id: number | null) => data.subscriptions.find(s => s.id === id);
  const live = data.subscriptions.filter(s => s.active), on = live.filter(s => !off.has(s.id)), ended = data.subscriptions.filter(s => !s.active);
  const ids = new Set(on.map(s => s.id));
  const rest = data.events.filter(e => e.status === "expected" && ym(e.day) === ym(data.today) && ids.has(e.subscription_id));
  const todo = on.filter(s => s.estimated && !s.free), free = on.filter(s => s.free);
  const removed = live.filter(s => off.has(s.id)), saved = sum(removed, s => s.year_cents), names = removed.map(s => s.name);
  const goto = (d: string) => { setView("almanaque"); setDay(d); };
  const active = (s: Sub, on: boolean) => act(["PUT", `/subscriptions/${s.id}/active`, { active: on }], { text: on ? `${s.name} vuelve a contar` : `${s.name}, de baja`, undo: ["PUT", `/subscriptions/${s.id}/active`, { active: !on }] });
  /** Deshacer deja el día como estaba: con su importe, como no cobrado o sin contestar. */
  const answered = (s: Sub, day: string, text: string): Done => {
    const path = `/subscriptions/${s.id}/charges/${day}`, old = data.paid.find(p => p.subscription_id === s.id && p.day === day);
    const no = data.events.some(e => e.subscription_id === s.id && e.day === day && e.status === "skipped");
    return { text, undo: old ? ["PUT", path, { paid: true, eur_cents: old.full_cents }] : no ? ["PUT", path, { paid: false }] : ["DELETE", path] };
  };
  const answer = (s: Sub, e: Ev, paid: boolean) => paid && !e.cents ? setOpen({ kind: "pay", id: s.id, day: e.day })
    : act(["PUT", `/subscriptions/${s.id}/charges/${e.day}`, { paid }], answered(s, e.day, paid ? `${s.name}, ${eur(e.cents)} pagados` : `${s.name}, no cobrado`));
  const toggle = (id: number) => setOff(o => { const n = new Set(o); if (!n.delete(id)) n.add(id); return n; });
  const sub = open && "id" in open && open.kind !== "decide" ? byId(open.id) : undefined;
  const decision = open?.kind === "decide" ? data.decisions.find(d => d.id === open.id) : undefined;

  return (
    <div className={removed.length ? "wrap room" : "wrap"}>
      <header className="hd">
        <div className="g">Subs</div>
        <nav className="seg" aria-label="Vistas">{(["mosaico", "almanaque", "gastado"] as const).map(v => <button key={v} aria-pressed={view === v} onClick={() => setView(v)}>{cap(v)}</button>)}</nav>
        <button className="add" aria-label="Añadir suscripción" onClick={() => setOpen({ kind: "new" })}><Line d="M12 5v14M5 12h14" /><span>Añadir</span></button>
      </header>
      {!data.subscriptions.length ? (
        <div className="empty"><h1>Aún no hay suscripciones</h1><p>Añade la primera y verás cuánto te cuesta al mes, al año y qué día se cobra</p><button className="btn pri" onClick={() => setOpen({ kind: "new" })}>Añadir suscripción</button>
          <h2>O empieza por una de estas</h2><div className="off">{Object.entries(COMMON).map(([id, sector]) => { const i = ICONS[id]; return <button key={id} onClick={() => setOpen({ kind: "new", hint: { name: i.name, sector } })}><Badge s={{ icon: id, name: i.name, color: i.color, ink: inkFor(i.color) }} />{i.name}</button>; })}</div></div>
      ) : (<>
        <section className="av" aria-label="Avisos">
          <p>{!rest.length ? `En ${MES[ym(data.today) % 12]} no queda ningún cobro` : <>En {MES[ym(data.today) % 12]} {rest.length === 1 ? "queda un cobro" : `quedan ${rest.length} cobros`}, <span className="n">{eur(sum(rest, e => e.cents))}</span></>}</p>
          <ul>
            {data.decisions.map(d => <li key={"d" + d.id} className="todo"><button className="go" onClick={() => setOpen({ kind: "decide", id: d.id })}><Badge s={byId(d.subscription_id) ?? { icon: "", name: "?", color: "#24406E", ink: "#FFFFFF" }} /><span><b>{byId(d.subscription_id)?.name ?? "Cobro desconocido"}<span className="n">{eur(d.eur_cents)}</span></b>{{ price_change: "No coincide con lo previsto", unknown: "Dime qué es", unexpected: "Fuera de fecha" }[d.kind]}</span></button></li>)}
            {data.notices.filter(n => ids.has(n.subscription_id)).map(n => { const s = byId(n.subscription_id)!; return (
              <li key={n.key}><button className="go" onClick={() => n.kind === "renew" ? setOpen({ kind: "sub", id: s.id }) : goto(n.day)}><Badge s={s} unsure={s.estimated} /><span><b>{s.name}{!missing(s) && <span className="n">{eur(n.cents)}</span>}</b>
                {n.kind === "renew" ? `Gratis hasta el ${longDate(n.day, data.today)}. Decide si sigues` : n.kind === "cancel" ? `Date de baja antes del ${longDate(n.day, data.today)}` : s.estimated ? `${cap(soon(n.day, data.today))}, por confirmar` : `${cap(soon(n.day, data.today))}${s.every_months > 1 ? `, ${cadence(s.every_months)}` : ""}`}</span></button>
                <button className="x" aria-label={`Quitar aviso de ${s.name}`} onClick={() => act(["POST", "/notices/dismiss", { key: n.key }], { text: `Aviso de ${s.name} quitado`, undo: ["DELETE", "/notices/dismiss", { key: n.key }] })}><Cross /></button></li>); })}
          </ul>
        </section>
        <main>{view === "mosaico" ? <Mosaico data={data} on={on} onOpen={s => setOpen({ kind: "sub", id: s.id })} /> : view === "gastado" ? <Gastado data={data} onOpen={s => setOpen({ kind: "sub", id: s.id })} onAnswer={answer} /> : <Almanaque data={data} on={on} day={day || data.today} onDay={setDay} onOpen={s => setOpen({ kind: "sub", id: s.id })} />}</main>
        {todo.length > 0 && <div className="off"><span>Por confirmar</span>{todo.map(s => <button key={s.id} onClick={() => setOpen({ kind: "edit", id: s.id })} aria-label={`Completar ${s.name}`}><Badge s={s} />{s.name}</button>)}</div>}
        {free.length > 0 && <div className="off"><span>Gratis por ahora</span>{free.map(s => <button key={s.id} onClick={() => setOpen({ kind: "sub", id: s.id })}><Badge s={s} />{s.name}, hasta el {longDate(s.anchor, data.today)}</button>)}</div>}
        {ended.length > 0 && <div className="off"><span>Dadas de baja</span>{ended.map(s => <button key={s.id} onClick={() => setOpen({ kind: "sub", id: s.id })}><Badge s={s} />{s.name}</button>)}</div>}
        {data.activity.length > 0 && <details className="log"><summary>Últimos cambios</summary><ul>{data.activity.filter((a, i, all) => a.text !== all[i - 1]?.text || a.day !== all[i - 1].day).map((a, i) => <li key={i}><span>{a.text.replace(/\.$/, "")}{a.actor === "bot" && ", apuntado por el bot"}</span><small>{a.day === data.today ? "Hoy" : longDate(a.day, data.today)}</small></li>)}</ul></details>}
      </>)}
      {data.password && <button className="link out" onClick={leave}>Cerrar sesión</button>}

      {open?.kind === "sub" && sub && <Detail key="sub" data={data} sub={sub} out={off.has(sub.id)} onClose={close} onEdit={() => setOpen({ kind: "edit", id: sub.id })}
        onToggle={() => { toggle(sub.id); close(); }} onActive={on => active(sub, on)} onDelete={() => act(["DELETE", `/subscriptions/${sub.id}`], { text: `${sub.name}, borrada` })}
        onAnswer={(e, paid) => answer(sub, e, paid)} onPay={() => setOpen({ kind: "pay", id: sub.id, day: pendingOf(data).find(e => e.subscription_id === sub.id)?.day ?? data.today })}
        onRemove={p => act(["DELETE", `/subscriptions/${sub.id}/charges/${p.day}`], answered(sub, p.day, `Cobro de ${sub.name} quitado`))} />}
      {open?.kind === "pay" && sub && <Pay key="pay" data={data} sub={sub} day={open.day} onClose={close} onSave={async (day, eur_cents) => {
        const then = answered(sub, day, `${sub.name}, cobro guardado`);
        await api("PUT", `/subscriptions/${sub.id}/charges/${day}`, { paid: true, eur_cents });
        close(); await load(); setDone(then);
      }} />}

      {(open?.kind === "new" || (open?.kind === "edit" && sub)) && <Form key="form" data={data} sub={sub} from={open.kind === "new" ? open.from : undefined} hint={open.kind === "new" ? open.hint : undefined} onClose={close}
        onSave={async (i: SubInput) => {
          if (sub) await api("PUT", `/subscriptions/${sub.id}`, i);
          else if (open.kind === "new" && open.from) await api("POST", `/decisions/${open.from.id}`, { action: "create", subscription: i });
          else await api("POST", "/subscriptions", i);
          close(); await load(); setDone({ text: sub ? `${i.name}, guardada` : `${i.name}, añadida` });
        }} />}
      {decision && <Decide d={decision} sub={byId(decision.subscription_id)} live={live} today={data.today} onClose={close} onNew={() => setOpen({ kind: "new", from: decision })} onPick={b => act(["POST", `/decisions/${decision.id}`, b], { text: "Decisión guardada" })} />}

      <div className="dock">
        {oops}
        <div role="status">{done && <div className="toast"><span>{done.text}</span>{done.undo && <button onClick={() => act(done.undo!, { text: "Deshecho" })}>Deshacer</button>}</div>}</div>
        {removed.length > 0 && <section className="sim" aria-label="Prueba sin contar"><div className="outs">{removed.map(s => <button key={s.id} title={`Volver a contar ${s.name}`} aria-label={`Volver a contar ${s.name}`} onClick={() => toggle(s.id)}><Badge s={s} /></button>)}</div>
          <p>{names.length === 1 ? `Sin ${names[0]}` : `Sin estas ${names.length}`}<b>Ahorras <span className="n">{eur(saved / 12)}</span> al mes, <span className="n">{eur(saved)}</span> al año</b></p><button className="btn sml" onClick={() => setOff(new Set())}>Volver</button></section>}
      </div>
    </div>
  );
}

function Decide({ d, sub, live, today, onPick, onNew, onClose }: { d: Decision; sub?: Sub; live: Sub[]; today: string; onPick: (b: object) => void; onNew: () => void; onClose: () => void }) {
  const [to, setTo] = useState(live[0]?.id);
  return (
    <Dialog title={sub?.name ?? "Cobro desconocido"} onClose={onClose} head={sub && <Badge s={sub} />}>
      <dl><dt>Cobrado</dt><dd className="n">{eur(d.eur_cents)}</dd>{!!d.previous_cents && <><dt>Previsto</dt><dd className="n">{eur(d.previous_cents)}</dd></>}<dt>Día</dt><dd>{longDate(d.charged_on, today)}</dd><dt>En el banco</dt><dd>{d.descriptor}</dd></dl>
      <div className="stack">
        {d.kind === "price_change" && <><button className="btn pri" onClick={() => onPick({ action: "accept" })}>Es el precio nuevo</button><button className="btn" onClick={() => onPick({ action: "once" })}>Solo ha sido esta vez</button><button className="btn danger" onClick={() => onPick({ action: "cancel" })}>Quiero darme de baja</button></>}
        {d.kind === "unexpected" && <><button className="btn pri" onClick={() => onPick({ action: "accept" })}>Es correcto</button><button className="btn" onClick={() => onPick({ action: "ignore" })}>No lo cuentes</button></>}
        {d.kind === "unknown" && <><button className="btn pri" onClick={onNew}>Es una suscripción nueva</button>
          {live.length > 0 && <><label>Es de una que ya tengo<select value={to} onChange={e => setTo(+e.target.value)}>{live.map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</select></label><button className="btn" onClick={() => onPick({ action: "assign", subscription_id: to })}>Asignar</button></>}
          <button className="btn" onClick={() => onPick({ action: "ignore" })}>No es una suscripción</button></>}
        <button className="btn" onClick={onClose}>Decidir luego</button>
      </div>
    </Dialog>
  );
}
