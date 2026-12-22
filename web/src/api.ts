export type Sector = { id: string; name: string; color: string; ink: string };
export type Sub = {
  id: number; name: string; icon: string; color: string; ink: string; sector_id: string; every_months: number;
  anchor: string; ended_on: string | null; account: string; share_bp: number; match_text: string; note: string;
  estimated: boolean; trial: boolean; free: boolean; cancel_requested: boolean; amount_cents: number; currency: string; eur_cents: number;
  mine_cents: number; month_cents: number; year_cents: number; active: boolean; next_on: string | null;
};
/** `cents` is your share and `full_cents` the full charge, the one that reaches the card. */
export type Ev = { day: string; subscription_id: number; cents: number; full_cents: number; status: "charged" | "review" | "passed" | "skipped" | "expected" };
export type Paid = { subscription_id: number; day: string; cents: number; full_cents: number; by_hand: boolean };
export type Notice = { key: string; kind: "cancel" | "periodic" | "soon" | "renew"; subscription_id: number; day: string; cents: number; full_cents: number };
export type Decision = {
  id: number; kind: "price_change" | "unknown" | "unexpected"; previous_cents: number | null; subscription_id: number | null;
  charged_on: string; eur_cents: number; amount_cents: number; currency: string; descriptor: string;
};
export type Overview = {
  today: string; from: string; to: string; subscriptions: Sub[]; sectors: Sector[]; events: Ev[]; paid: Paid[]; notices: Notice[];
  decisions: Decision[]; activity: { day: string; actor: string; text: string }[];
  /** Sign-in uses a password, so there is a session to close. */
  password: boolean;
};
/** Expected charges whose day has come and still have no answer, newest first. */
export const pendingOf = (o: Overview) => o.events.filter(e => e.status === "passed" || (e.status === "expected" && e.day === o.today)).reverse();
export type SubInput = {
  name: string; icon: string; color: string; ink: string; sector_id: string; every_months: number; anchor: string;
  amount_cents: number; currency: string; eur_cents: number | null; price_from: string | null; account: string;
  share_bp: number; match_text: string; note: string; estimated: boolean; trial: boolean;
};

/** No session: show the sign-in screen. */
export class Locked extends Error {}

export async function api<T = void>(method: string, path: string, body?: unknown): Promise<T> {
  let r: Response;
  try {
    // When the session expires, Cloudflare redirects to its own sign-in page: do not follow it.
    r = await fetch("/api" + path, {
      method, redirect: "manual",
      headers: body === undefined ? undefined : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new Error("No hay conexión con Subs. Comprueba tu red y vuelve a intentarlo.");
  }
  if (r.type === "opaqueredirect") throw new Error("Tu sesión ha caducado. Recarga la página.");
  if (!r.ok) {
    const e = await r.json().catch(() => null);
    throw new (r.status === 401 ? Locked : Error)(e?.error ?? "Hay algún dato que no vale. Revísalo.");
  }
  return r.status === 204 ? (undefined as T) : r.json();
}
