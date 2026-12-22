import { useState, type FormEvent } from "react";
import { api } from "./api";

export function Login({ onIn }: { onIn: () => Promise<void> }) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const password = String(new FormData(e.currentTarget).get("password") ?? "");
    setBusy(true); setError("");
    try { await api("POST", "/session", { password }); await onIn(); } catch (err) { setError((err as Error).message.replace(/\.$/, "")); }
    setBusy(false);
  }
  return (
    <main className="login">
      <img src="/icon.svg" alt="" width="64" height="64" />
      <h1>Entra en Subs</h1>
      <form className="stack" onSubmit={submit}>
        <label>Contraseña<input type="password" name="password" required autoFocus autoComplete="current-password" aria-describedby="fallo" /></label>
        <p id="fallo" className="danger" role="alert">{error}</p>
        <button className="btn pri" disabled={busy}>{busy ? "Entrando" : "Entrar"}</button>
      </form>
    </main>
  );
}
