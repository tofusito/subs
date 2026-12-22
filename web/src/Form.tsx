import { useRef, useState, type ChangeEvent, type FormEvent } from "react";
import type { Decision, Overview, Sub, SubInput } from "./api";
import { Badge, Dialog, ICONS, Line } from "./bits";
import { asText, cents, eur, inkFor } from "./lib";
import { open, render, type Picture } from "./picture";

export type Hint = { name: string; sector: string };

const EVERY = [[1, "Cada mes"], [2, "Cada 2 meses"], [3, "Cada 3 meses"], [6, "Cada 6 meses"], [12, "Cada año"], [24, "Cada 2 años"]] as const;
const plain = (s: string) => s.normalize("NFD").replace(/[^a-zA-Z0-9]/g, "").toLowerCase();
const guess = (name: string) => {
  const n = plain(name);
  return n.length < 2 ? "" : Object.keys(ICONS).filter(k => { const p = plain(ICONS[k].name); return p.length > 1 && n.includes(p); }).sort((a, b) => ICONS[b].name.length - ICONS[a].name.length)[0] ?? "";
};

export function Form({ data, sub, from, hint, onSave, onClose }: {
  data: Overview; sub?: Sub; from?: Decision; hint?: Hint; onSave: (i: SubInput) => Promise<void>; onClose: () => void;
}) {
  const [name, setName] = useState(sub?.name ?? hint?.name ?? "");
  const [icon, setIcon] = useState<string | null>(sub ? sub.icon : null);
  const [color, setColor] = useState(sub?.color ?? "");
  const [currency, setCurrency] = useState(sub?.currency ?? from?.currency ?? "EUR");
  const start = sub ?? from;
  const unknown = sub?.eur_cents === 0;
  const [amount, setAmount] = useState(start && !unknown ? asText(start.amount_cents) : "");
  const [euro, setEuro] = useState(start && !unknown ? asText(start.eur_cents) : "");
  const [estimated, setEstimated] = useState(sub?.estimated ?? false);
  const [trial, setTrial] = useState(sub?.trial ?? false);
  const [every, setEvery] = useState(sub?.every_months ?? 1);
  const [share, setShare] = useState(asText(sub?.share_bp ?? 10000).replace(/,00$/, ""));
  const [picture, setPicture] = useState<Picture | null>(null);
  const [odd, setOdd] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const [dirty, setDirty] = useState(false);
  const [leaving, setLeaving] = useState(false);
  // Any edit, including the ones made with buttons, asks for confirmation again before closing.
  const touch = () => { setDirty(true); setLeaving(false); };
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const chosen = icon ?? guess(name);
  const shown = color || ICONS[chosen]?.color || "#24406E";
  const changed = !!sub && !sub.estimated && !sub.free && (cents(amount) !== sub.amount_cents || currency !== sub.currency || (currency !== "EUR" && cents(euro) !== sub.eur_cents));

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const f = new FormData(e.currentTarget), text = (k: string) => String(f.get(k) ?? "").trim();
    const empty = (estimated || trial) && !amount.trim();
    const a = empty ? 0 : cents(amount), x = empty ? 0 : cents(euro), part = cents(share);
    if (a === null || (currency !== "EUR" && x === null)) return setError("Escribe el importe con números, por ejemplo 12,99");
    if (part === null || part < 1 || part > 10000) return setError("Tu parte va de 1 a 100");
    setBusy(true); setError("");
    try {
      await onSave({
        name: name.trim(), icon: chosen, color: shown, ink: sub && !color && icon === sub.icon ? sub.ink : inkFor(shown), sector_id: text("sector"), every_months: every, anchor: text("anchor"),
        amount_cents: a, currency, eur_cents: currency === "EUR" ? null : x, price_from: changed ? text("price_from") || null : null,
        account: text("account"), share_bp: part, match_text: text("match"), note: text("note"), estimated, trial,
      });
    } catch (err) { setError((err as Error).message); setBusy(false); }
  }
  const pick = (id: string) => { touch(); setIcon(id); setColor(ICONS[id]?.color ?? "#24406E"); setPicture(null); setOdd(""); };
  const own = chosen.startsWith("data:");
  const wear = (p: Picture) => { touch(); setPicture(p); setIcon(render(p)); setColor(p.ground); };
  async function upload(e: ChangeEvent<HTMLInputElement>) {
    const f = e.target.files?.[0];
    e.target.value = ""; // So the same file can be picked again.
    if (!f) return;
    setOdd("");
    try { wear(await open(f)); } catch (err) { setOdd((err as Error).message); }
  }
  const list = Object.keys(ICONS).sort((a, b) => +!!ICONS[b].generic - +!!ICONS[a].generic);
  if (ICONS[chosen]) list.sort((a, b) => +(b === chosen) - +(a === chosen));
  const setPart = (v: string) => { setShare(v); touch(); };
  const leave = () => { if (dirty && !leaving) setLeaving(true); else onClose(); };
  const bp = cents(share), full = currency === "EUR" ? cents(amount) : cents(euro);
  return (
    <Dialog write={!sub} title={sub ? `Editar ${sub.name}` : "Añadir suscripción"} onClose={leave} head={<Badge s={{ icon: chosen, name, color: shown, ink: inkFor(shown) }} />}>
      <form onSubmit={submit} onChange={touch}>
        <label className="wide">Nombre<input value={name} onChange={e => setName(e.target.value)} required maxLength={60} autoComplete="off" /></label>
        <details className="wide"><summary>Elegir o subir un icono</summary>
          <div className="own">
            {own && <Badge s={{ icon: chosen, name, color: shown, ink: inkFor(shown) }} />}
            <div>
              <button type="button" className="btn" onClick={() => file.current?.click()}><Line d="M12 16V4M7 9l5-5 5 5M4 20h16" />{own ? "Subir otra imagen" : "Subir una imagen"}</button>
              {picture && <div className="fit">
                <div className="seg" role="group" aria-label="Ajuste"><button type="button" aria-pressed={!picture.fill} onClick={() => wear({ ...picture, fill: false })}>Encajar</button><button type="button" aria-pressed={picture.fill} onClick={() => wear({ ...picture, fill: true })}>Rellenar</button></div>
                {picture.grounds.length > 0 && <div className="grounds" role="group" aria-label="Fondo">{picture.grounds.map((c, i) => <button type="button" key={c} style={{ background: c }} aria-label={`Fondo ${i + 1}`} aria-pressed={picture.ground === c} onClick={() => wear({ ...picture, ground: c })} />)}</div>}
              </div>}
            </div>
            <input ref={file} type="file" accept="image/*" hidden onChange={upload} />
            {odd ? <p className="danger" role="alert">{odd}</p> : !own && <small>De cualquier tamaño, se recorta y se comprime sola</small>}
          </div>
          <div className="picks" role="group" aria-label="Icono">
            <button type="button" aria-label="Usar la inicial" title="Usar la inicial" aria-pressed={chosen === ""} onClick={() => pick("")}><Badge s={{ icon: "", name: name || "A", color: "#24406E", ink: "#FFFFFF" }} /></button>
            {list.map(id => <button type="button" key={id} aria-label={ICONS[id].name} title={ICONS[id].name} aria-pressed={chosen === id} onClick={() => pick(id)}><Badge s={{ icon: id, name: "", color: ICONS[id].color, ink: inkFor(ICONS[id].color) }} /></button>)}
          </div>
        </details>
        <label>Importe<input inputMode="decimal" value={amount} onChange={e => setAmount(e.target.value)} required={!estimated && !trial} placeholder="12,99" /></label>
        <label>Moneda<select value={currency} onChange={e => setCurrency(e.target.value)}>{[...new Set(["EUR", "USD", "GBP", "THB", "CHF", currency])].map(c => <option key={c}>{c}</option>)}</select></label>
        {currency !== "EUR" && <label className="wide">Cuánto te cobran en euros<input inputMode="decimal" value={euro} onChange={e => setEuro(e.target.value)} required={!estimated && !trial} /></label>}
        {changed && <label className="wide">El precio nuevo vale desde<input type="date" name="price_from" defaultValue={data.today} required /></label>}
        <label>Se cobra<select value={every} onChange={e => setEvery(+e.target.value)}>{[...EVERY.map(x => [...x] as [number, string]), ...(EVERY.some(x => x[0] === every) ? [] : [[every, `Cada ${every} meses`] as [number, string]])].map(([n, t]) => <option key={n} value={n}>{t}</option>)}</select></label>
        <label>{trial ? "Gratis hasta el" : "Día de un cobro"}<input type="date" name="anchor" required defaultValue={sub?.anchor ?? from?.charged_on ?? data.today} /></label>
        <div className="wide part" role="group" aria-label="Tu parte">
          <label htmlFor="share">Tu parte{full !== null && bp !== null && bp > 0 && bp < 10000 && <small className="n">Pagas {eur(Math.round((full * bp) / 10000))}</small>}</label>
          <div><div className="seg"><button type="button" aria-pressed={bp === 10000} onClick={() => setPart("100")}>Entera</button><button type="button" aria-pressed={bp === 5000} onClick={() => setPart("50")}>A medias</button></div>
            <span className="pct"><input id="share" inputMode="decimal" value={share} onChange={e => setShare(e.target.value)} required />%</span></div>
        </div>
        <label className="wide">Sector<select name="sector" defaultValue={sub?.sector_id ?? hint?.sector ?? "ocio"}>{data.sectors.map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</select></label>
        <label className="chk wide"><input type="checkbox" checked={estimated} onChange={e => setEstimated(e.target.checked)} />Me falta confirmar el día o el importe</label>
        <label className="chk wide"><input type="checkbox" checked={trial} onChange={e => setTrial(e.target.checked)} /><span>Es gratis por ahora<small>Te aviso antes de que acabe para que decidas</small></span></label>
        <details className="wide" open={!!from}><summary>Banco y nota</summary>
          <div className="stack">
            <label>Cuenta de cargo<input name="account" maxLength={60} defaultValue={sub?.account ?? ""} /></label>
            <label>Texto en el banco<small>Con esto el bot reconoce el cobro</small><input name="match" maxLength={80} defaultValue={sub?.match_text ?? from?.descriptor.slice(0, 80) ?? ""} /></label>
            <label>Nota<input name="note" maxLength={200} defaultValue={sub?.note ?? ""} /></label>
          </div>
        </details>
        <div className="foot wide">
          {error && <p className="danger" role="alert">{error}</p>}
          {leaving ? <div className="act" role="alert"><p className="wide">Hay cambios sin guardar</p><button type="button" className="btn" onClick={onClose}>Descartar</button><button type="button" key="stay" className="btn pri" onClick={() => setLeaving(false)}>Seguir editando</button></div>
            : <div className="act"><button type="button" className="btn" onClick={leave}>Cancelar</button><button key="save" className="btn pri" disabled={busy}>{busy ? "Guardando" : "Guardar"}</button></div>}
        </div>
      </form>
    </Dialog>
  );
}
