import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import icons from "./icons.json";
import { eur, sum } from "./lib";
export type Icon = { name: string; color: string; path: string; generic?: boolean };
export const ICONS = icons as Record<string, Icon>;

type Look = { icon: string; name: string };
export const Glyph = ({ icon, name }: Look) =>
  icon.startsWith("data:") ? <img src={icon} alt="" /> : ICONS[icon] ? <svg viewBox="0 0 24 24" aria-hidden="true"><path fillRule="evenodd" d={ICONS[icon].path} /></svg> : <span className="letter" aria-hidden="true">{name.trim().charAt(0).toUpperCase() || "?"}</span>;
export const Badge = ({ s, unsure }: { s: Look & { color: string; ink: string }; unsure?: boolean }) => (
  <span className={unsure ? "ic unsure" : "ic"} style={{ "--c": s.color, "--i": s.ink } as React.CSSProperties}><Glyph {...s} /></span>
);
/** Como `both`, con tu parte en letra pequeña. */
export const Price = ({ full, mine, d }: { full: number; mine: number; d?: number }) => <>{eur(full, d)}{full !== mine && <> <small className="mine">({eur(mine, d)})</small></>}</>;
/** Lo mismo con la suma de varios cobros. */
export const Total = ({ of, d }: { of: { cents: number; full_cents: number }[]; d?: number }) => <Price full={sum(of, e => e.full_cents)} mine={sum(of, e => e.cents)} d={d} />;
export const Line = ({ d }: { d: string }) => <svg className="l" viewBox="0 0 24 24" aria-hidden="true"><path d={d} /></svg>;
export const Cross = () => <Line d="M6 6l12 12M18 6L6 18" />;

/** Recuerda en este navegador la última elección. Sin almacenamiento, funciona igual pero no la recuerda. */
export function useSaved<T extends string>(key: string, options: readonly T[]) {
  const [value, set] = useState<T>(() => { try { return options.find(o => o === localStorage.getItem(key)) ?? options[0]; } catch { return options[0]; } });
  return [value, (v: T) => { set(v); try { localStorage.setItem(key, v); } catch { /* no se recuerda */ } }] as const;
}

/** `cover` pinta la cabecera con el color de la suscripción. `write` lleva el cursor al primer campo. Si no, el foco va al título y en el móvil no salta el teclado. */
export function Dialog({ title, onClose, children, head, write, cover }: { title: string; onClose: () => void; children: ReactNode; head?: ReactNode; write?: boolean; cover?: { color: string; ink: string; body: ReactNode } }) {
  const ref = useRef<HTMLDialogElement>(null);
  // Con useLayoutEffect se cierra antes de salir de la página, y el foco vuelve a donde estaba.
  useLayoutEffect(() => {
    const d = ref.current!;
    if (!d.open) d.showModal();
    d.querySelector<HTMLElement>(write ? "input" : "h2")?.focus();
    return () => d.close();
  }, []);
  // Se cierra pulsando fuera solo si también se empezó a pulsar fuera: así no se pierde un formulario al seleccionar texto.
  const down = useRef(false);
  // Tras varios Escape o «atrás» seguidos, el navegador lo cierra sin dejar evitarlo. Si había algo que confirmar, se vuelve a abrir donde estaba.
  const held = useRef<HTMLElement>(null);
  const forced = () => {
    if (!ref.current || ref.current.open) return;
    flushSync(onClose);
    if (ref.current && !ref.current.open) { ref.current.showModal(); (held.current?.isConnected ? held.current : ref.current.querySelector<HTMLElement>("h2"))?.focus(); }
  };
  return (
    <dialog ref={ref} aria-labelledby="dt" onCancel={e => { if (e.cancelable) { e.preventDefault(); onClose(); } else held.current = document.activeElement as HTMLElement; }} onClose={forced}
      onPointerDown={e => { down.current = e.target === ref.current; }} onClick={e => { if (e.target === ref.current && down.current) onClose(); }}>
      <div className="sheet">
        <header className={cover && "cover"} style={cover && { background: cover.color, color: cover.ink }}>{head}<h2 id="dt" tabIndex={-1}>{title}</h2><button type="button" className="x" aria-label="Cerrar" onClick={onClose}><Cross /></button>{cover?.body}</header>
        {children}
      </div>
    </dialog>
  );
}
