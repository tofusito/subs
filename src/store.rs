use crate::domain::*;
use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug)]
pub struct Error(pub StatusCode, pub String);
pub type Res<T> = Result<T, Error>;
impl Error {
    pub fn bad(m: impl Into<String>) -> Self {
        Error(StatusCode::BAD_REQUEST, m.into())
    }
    pub fn conflict(m: impl Into<String>) -> Self {
        Error(StatusCode::CONFLICT, m.into())
    }
    pub fn missing(m: impl Into<String>) -> Self {
        Error(StatusCode::NOT_FOUND, m.into())
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("sqlite: {e}");
        Error(StatusCode::INTERNAL_SERVER_ERROR, "No se ha podido guardar o leer. Inténtalo otra vez.".into())
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;")?;
    c.execute_batch(include_str!("schema.sql"))?;
    // Your share of a past charge. Empty while the current one applies; it is fixed when that changes (`update_sub`).
    if c.query_row("SELECT count(*) FROM pragma_table_info('charges') WHERE name='share_bp'", [], |r| r.get::<_, i64>(0))? == 0 {
        c.execute_batch("ALTER TABLE charges ADD COLUMN share_bp INTEGER")?;
    }
    Ok(c)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Actor {
    Person,
    Bot,
}
fn log(c: &Connection, day: NaiveDate, who: Actor, text: &str) -> Res<()> {
    let who = if who == Actor::Bot { "bot" } else { "persona" };
    c.execute("INSERT INTO activity(day,actor,text) VALUES(?,?,?)", params![day, who, text])?;
    Ok(())
}
pub fn euros(cents: i64) -> String {
    format!("{},{:02} €", cents / 100, cents % 100)
}

/// Signs this installation's passes.
pub fn session_key(c: &Connection) -> rusqlite::Result<Vec<u8>> {
    c.query_row("SELECT secret FROM session_key", [], |r| r.get(0))
}

// ---------- subscriptions ----------

#[derive(Serialize, Clone)]
pub struct Price {
    pub valid_from: NaiveDate,
    pub amount_cents: i64,
    pub currency: String,
    pub eur_cents: i64,
}
#[derive(Serialize, Clone)]
pub struct Sub {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub ink: String,
    pub sector_id: String,
    pub every_months: u32,
    pub anchor: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    pub account: String,
    pub share_bp: i64,
    pub match_text: String,
    pub note: String,
    /// Some detail (day or amount) is unconfirmed. A zero amount means "unknown".
    pub estimated: bool,
    pub cancel_requested: bool,
    /// Free until `anchor`, its first charge. It does not count until then.
    pub trial: bool,
    /// Oldest to newest. Never empty.
    pub prices: Vec<Price>,
}
impl Sub {
    pub fn price_at(&self, day: NaiveDate) -> &Price {
        self.prices.iter().rev().find(|p| p.valid_from <= day).unwrap_or(&self.prices[0])
    }
    fn mine(&self, cents: i64) -> i64 {
        share(cents, self.share_bp)
    }
    fn free(&self, today: NaiveDate) -> bool {
        self.trial && today < self.anchor
    }
    /// Your share of a full year, rounded only once.
    fn year(&self, today: NaiveDate) -> i64 {
        if self.free(today) { 0 } else { self.mine(per_year(self.price_at(today).eur_cents, self.every_months)) }
    }
    fn active(&self, today: NaiveDate) -> bool {
        self.ended_on.is_none_or(|e| e >= today)
    }
    fn due(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        occurrences(self.anchor, self.every_months, self.ended_on, from, to)
    }
}

pub fn subs(c: &Connection) -> Res<Vec<Sub>> {
    let mut prices = c.prepare("SELECT valid_from,amount_cents,currency,eur_cents FROM prices WHERE subscription_id=? ORDER BY valid_from")?;
    let mut q = c.prepare("SELECT id,name,icon,color,ink,sector_id,every_months,anchor,ended_on,account,share_bp,match_text,estimated,cancel_requested,note,trial FROM subscriptions ORDER BY name COLLATE NOCASE")?;
    let rows = q.query_map([], |r| {
        let id: i64 = r.get(0)?;
        Ok(Sub {
            id, name: r.get(1)?, icon: r.get(2)?, color: r.get(3)?, ink: r.get(4)?, sector_id: r.get(5)?,
            every_months: r.get(6)?, anchor: r.get(7)?, ended_on: r.get(8)?, account: r.get(9)?,
            share_bp: r.get(10)?, match_text: r.get(11)?, estimated: r.get(12)?, cancel_requested: r.get(13)?, note: r.get(14)?, trial: r.get(15)?,
            prices: prices
                .query_map([id], |p| Ok(Price { valid_from: p.get(0)?, amount_cents: p.get(1)?, currency: p.get(2)?, eur_cents: p.get(3)? }))?
                .collect::<Result<_, _>>()?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
fn sub(c: &Connection, id: i64) -> Res<Sub> {
    subs(c)?.into_iter().find(|s| s.id == id).ok_or_else(|| Error::missing("Esa suscripción no existe."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubInput {
    pub name: String,
    #[serde(default)]
    pub icon: String,
    pub color: String,
    pub ink: String,
    pub sector_id: String,
    pub every_months: u32,
    pub anchor: NaiveDate,
    pub amount_cents: i64,
    pub currency: String,
    /// Required when the currency is not the euro.
    pub eur_cents: Option<i64>,
    /// When the amount starts to apply. Ignored on creation: it applies from the first charge.
    pub price_from: Option<NaiveDate>,
    #[serde(default)]
    pub account: String,
    #[serde(default = "whole")]
    pub share_bp: i64,
    #[serde(default)]
    pub match_text: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub estimated: bool,
    #[serde(default)]
    pub trial: bool,
}
fn whole() -> i64 {
    10_000
}
const MAX_CENTS: i64 = 100_000_000;

fn check_money(amount: i64, currency: &str, eur: Option<i64>) -> Res<i64> {
    if !(1..=MAX_CENTS).contains(&amount) {
        return Err(Error::bad("El importe tiene que ser mayor que cero."));
    }
    check_currency(currency)?;
    match (currency, eur) {
        ("EUR", None) => Ok(amount),
        ("EUR", Some(e)) if e == amount => Ok(amount),
        ("EUR", _) => Err(Error::bad("Los dos importes en euros no coinciden.")),
        (_, Some(e)) if (1..=MAX_CENTS).contains(&e) => Ok(e),
        _ => Err(Error::bad("Falta el importe en euros.")),
    }
}
fn check_currency(currency: &str) -> Res<()> {
    if currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()) { Ok(()) } else { Err(Error::bad("La moneda va con tres letras, como EUR o USD.")) }
}
fn check_year(d: NaiveDate) -> Res<()> {
    if (2000..=2100).contains(&d.year()) { Ok(()) } else { Err(Error::bad("La fecha no es válida.")) }
}
const MAX_PICTURE: usize = 24 * 1024;
/// The name of a catalog icon, nothing, or a custom image already shrunk by the web app. Never SVG.
fn check_icon(icon: &str) -> Res<()> {
    let Some(data) = icon.strip_prefix("data:") else {
        let known = icon.len() <= 40 && icon.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        return if known { Ok(()) } else { Err(Error::bad("Ese icono no existe.")) };
    };
    let bad = || Error::bad("Esa imagen no vale. Prueba con otra.");
    let (kind, text) = data.split_once(";base64,").ok_or_else(bad)?;
    if text.len() > MAX_PICTURE * 4 / 3 + 4 {
        return Err(Error::bad("La imagen pesa demasiado."));
    }
    let b = STANDARD.decode(text).map_err(|_| bad())?;
    let fits = match kind {
        "image/webp" => b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP",
        "image/jpeg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        _ => false,
    };
    if fits { Ok(()) } else { Err(bad()) }
}
fn check_sub(c: &Connection, i: &SubInput) -> Res<i64> {
    let hex = |s: &str| s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if i.name.trim().is_empty() || i.name.chars().count() > 60 {
        return Err(Error::bad("Pon un nombre de hasta 60 letras."));
    }
    if i.account.chars().count() > 60 || i.match_text.chars().count() > 80 || i.note.chars().count() > 200 {
        return Err(Error::bad("Hay un texto demasiado largo."));
    }
    if !i.match_text.is_empty() && normalize(&i.match_text).chars().count() < 3 {
        return Err(Error::bad("El texto del banco necesita al menos 3 letras."));
    }
    check_icon(&i.icon)?;
    if !hex(&i.color) || !hex(&i.ink) {
        return Err(Error::bad("El color no es válido."));
    }
    if !(1..=60).contains(&i.every_months) || !(1..=10_000).contains(&i.share_bp) {
        return Err(Error::bad("La periodicidad o tu parte no son válidas."));
    }
    check_year(i.anchor)?;
    if let Some(d) = i.price_from {
        check_year(d)?;
    }
    if c.query_row("SELECT 1 FROM sectors WHERE id=?", [&i.sector_id], |_| Ok(())).optional()?.is_none() {
        return Err(Error::bad("Ese sector no existe."));
    }
    if i.amount_cents == 0 {
        check_currency(&i.currency)?;
        return if i.estimated || i.trial { Ok(0) } else { Err(Error::bad("Falta el importe. Si no lo sabes, márcala por confirmar.")) };
    }
    check_money(i.amount_cents, &i.currency, i.eur_cents)
}
fn set_price(c: &Connection, id: i64, from: NaiveDate, amount: i64, currency: &str, eur: i64) -> Res<()> {
    c.execute(
        "INSERT INTO prices VALUES(?,?,?,?,?) ON CONFLICT(subscription_id,valid_from) DO UPDATE SET amount_cents=excluded.amount_cents,currency=excluded.currency,eur_cents=excluded.eur_cents",
        params![id, from, amount, currency, eur],
    )?;
    Ok(())
}

fn insert_sub(c: &Connection, i: &SubInput) -> Res<i64> {
    let eur = check_sub(c, i)?;
    c.execute(
        "INSERT INTO subscriptions(name,icon,color,ink,sector_id,every_months,anchor,account,share_bp,match_text,estimated,note,trial) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
        params![i.name.trim(), i.icon, i.color, i.ink, i.sector_id, i.every_months, i.anchor, i.account.trim(), i.share_bp, i.match_text.trim(), i.estimated, i.note.trim(), i.trial],
    )?;
    let id = c.last_insert_rowid();
    set_price(c, id, i.anchor, i.amount_cents, &i.currency, eur)?;
    Ok(id)
}
pub fn create_sub(c: &mut Connection, today: NaiveDate, i: &SubInput) -> Res<i64> {
    let t = c.transaction()?;
    let id = insert_sub(&t, i)?;
    log(&t, today, Actor::Person, &format!("Has añadido {}.", i.name.trim()))?;
    t.commit()?;
    Ok(id)
}
pub fn update_sub(c: &mut Connection, today: NaiveDate, id: i64, i: &SubInput) -> Res<()> {
    let t = c.transaction()?;
    let old = sub(&t, id)?;
    let eur = check_sub(&t, i)?;
    t.execute(
        "UPDATE subscriptions SET name=?,icon=?,color=?,ink=?,sector_id=?,every_months=?,anchor=?,account=?,share_bp=?,match_text=?,estimated=?,note=?,trial=? WHERE id=?",
        params![i.name.trim(), i.icon, i.color, i.ink, i.sector_id, i.every_months, i.anchor, i.account.trim(), i.share_bp, i.match_text.trim(), i.estimated, i.note.trim(), i.trial, id],
    )?;
    if old.share_bp != i.share_bp {
        // What is already paid was paid with the share of that time.
        t.execute("UPDATE charges SET share_bp=? WHERE subscription_id=? AND share_bp IS NULL", params![old.share_bp, id])?;
    }
    let p = old.price_at(today);
    if (p.amount_cents, p.currency.as_str(), p.eur_cents) != (i.amount_cents, i.currency.as_str(), eur) {
        // Correcting a provisional detail is not a price rise: the old amount was never right.
        let from = if old.estimated || old.free(today) {
            t.execute("DELETE FROM prices WHERE subscription_id=?", [id])?;
            i.anchor
        } else {
            // There is nothing to keep before its first price: without this, the old one would come back that day.
            i.price_from.unwrap_or(today).max(old.prices[0].valid_from)
        };
        set_price(&t, id, from, i.amount_cents, &i.currency, eur)?;
        let when = if from > today && !i.trial { from.format(" el %d/%m/%Y").to_string() } else { String::new() };
        log(&t, today, Actor::Person, &format!("{} pasa de {} a {}{when}.", i.name.trim(), euros(p.eur_cents), euros(eur)))?;
    } else {
        log(&t, today, Actor::Person, &format!("Has cambiado los datos de {}.", i.name.trim()))?;
    }
    t.commit()?;
    Ok(())
}
/// `Some(date)` cancels it on that day; `None` brings it back.
pub fn end_sub(c: &mut Connection, today: NaiveDate, id: i64, ended: Option<NaiveDate>) -> Res<()> {
    let t = c.transaction()?;
    let s = sub(&t, id)?;
    t.execute("UPDATE subscriptions SET ended_on=?,cancel_requested=0 WHERE id=?", params![ended, id])?;
    let text = if ended.is_some() { format!("{} ya no cuenta.", s.name) } else { format!("{} vuelve a contar.", s.name) };
    log(&t, today, Actor::Person, &text)?;
    t.commit()?;
    Ok(())
}
/// With saved charges, it is only deleted when asked explicitly, and they go with it.
pub fn delete_sub(c: &mut Connection, today: NaiveDate, id: i64, with_charges: bool) -> Res<()> {
    let t = c.transaction()?;
    let s = sub(&t, id)?;
    if !with_charges && t.query_row("SELECT count(*) FROM charges WHERE subscription_id=? AND status<>'ignored'", [id], |r| r.get::<_, i64>(0))? > 0 {
        return Err(Error::conflict("Tiene cobros guardados. Elige qué hacer con ellos."));
    }
    t.execute("DELETE FROM decisions WHERE charge_id IN (SELECT id FROM charges WHERE subscription_id=?)", [id])?;
    t.execute("DELETE FROM charges WHERE subscription_id=?", [id])?;
    t.execute("DELETE FROM subscriptions WHERE id=?", [id])?;
    log(&t, today, Actor::Person, &format!("Has borrado {}.", s.name))?;
    t.commit()?;
    Ok(())
}

// ---------- charges ----------

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChargeInput {
    pub source: String,
    pub external_id: String,
    pub charged_on: NaiveDate,
    pub amount_cents: i64,
    pub currency: String,
    pub eur_cents: Option<i64>,
    pub descriptor: String,
    pub subscription_id: Option<i64>,
}

/// Records a charge already made. Repeating the same request returns the same result and duplicates nothing.
pub fn record_charge(c: &mut Connection, today: NaiveDate, i: &ChargeInput) -> Res<Value> {
    let eur = check_money(i.amount_cents, &i.currency, i.eur_cents)?;
    for (v, max) in [(&i.source, 40), (&i.external_id, 200), (&i.descriptor, 200)] {
        if v.trim().is_empty() || v.chars().count() > max {
            return Err(Error::bad("source, external_id y descriptor son obligatorios y breves."));
        }
    }
    if i.source.trim().eq_ignore_ascii_case(BY_HAND) {
        return Err(Error::bad("Ese origen está reservado para lo que se apunta a mano."));
    }
    check_year(i.charged_on)?;
    if i.charged_on > today {
        return Err(Error::bad("Solo se registran cobros que ya han pasado."));
    }
    let request = serde_json::to_string(i).expect("ChargeInput siempre es serializable");
    let t = c.transaction()?;
    let known: Option<(i64, String)> = t
        .query_row("SELECT id,request FROM charges WHERE source=? AND external_id=?", [&i.source, &i.external_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if let Some((id, before)) = known {
        if before != request {
            return Err(Error::conflict("Ese external_id ya existe con otros datos."));
        }
        return charge_result(&t, id, true);
    }

    let all = subs(&t)?;
    let found: Vec<&Sub> = match i.subscription_id {
        Some(id) => vec![all.iter().find(|s| s.id == id).ok_or_else(|| Error::missing("Esa suscripción no existe."))?],
        None => {
            let text = format!(" {} ", normalize(&i.descriptor));
            all.iter().filter(|s| !s.match_text.is_empty() && text.contains(&format!(" {} ", normalize(&s.match_text)))).collect()
        }
    };
    // With several candidates it does not guess: the person decides.
    let s = if let [one] = found[..] { Some(one) } else { None };
    let due = match s {
        Some(s) => free_due(&t, s, i.charged_on)?,
        None => None,
    };
    let price = s.zip(due).map(|(s, d)| s.price_at(d));
    let same = price.is_some_and(|p| p.currency == i.currency && p.amount_cents == i.amount_cents);
    let (status, kind) = match (s, due) {
        (None, _) => ("review", Some("unknown")),
        (_, None) => ("review", Some("unexpected")),
        _ if same => ("confirmed", None),
        _ => ("review", Some("price_change")),
    };
    t.execute(
        "INSERT INTO charges(subscription_id,due_on,charged_on,amount_cents,currency,eur_cents,descriptor,source,external_id,request,status) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
        params![s.map(|s| s.id), due, i.charged_on, i.amount_cents, i.currency, eur, i.descriptor.trim(), i.source, i.external_id, request, status],
    )?;
    let id = t.last_insert_rowid();
    if let Some(kind) = kind {
        t.execute("INSERT INTO decisions(kind,charge_id,previous_cents,created_on) VALUES(?,?,?,?)", params![kind, id, price.map(|p| p.eur_cents), today])?;
    }
    if let (Some(s), None) = (s, kind) {
        settle(&t, s, id, i.charged_on)?;
    }
    let who = s.map_or(i.descriptor.trim(), |s| &s.name);
    let text = match kind {
        None => format!("{who} cobró {}. Coincide.", euros(eur)),
        Some("price_change") => format!("{who} cobró {}, distinto de lo previsto. Te lo ha dejado para decidir.", euros(eur)),
        Some("unexpected") => format!("{who} cobró {} fuera de fecha. Te lo ha dejado para decidir.", euros(eur)),
        _ => format!("Cobro desconocido de {}. Te lo ha dejado para decidir.", euros(eur)),
    };
    log(&t, today, Actor::Bot, &text)?;
    let out = charge_result(&t, id, false)?;
    t.commit()?;
    Ok(out)
}

/// Source of the charges the person confirms, in the web app or through the bot.
const BY_HAND: &str = "manual";

/// The person's answer to "were you charged for this?".
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub paid: bool,
    /// The full charge in euros, if it was not the expected one. It does not change the subscription's price.
    pub eur_cents: Option<i64>,
}
/// Saves the answer for a day. Repeating it does not duplicate, and a different answer replaces it.
/// Never touches a charge from another source or the subscription's details.
pub fn answer(c: &mut Connection, today: NaiveDate, who: Actor, id: i64, day: NaiveDate, a: &Answer) -> Res<()> {
    check_year(day)?;
    if day > today {
        return Err(Error::bad("Ese día aún no ha llegado."));
    }
    if !a.paid && a.eur_cents.is_some() {
        return Err(Error::bad("Si no se ha cobrado, no lleva importe."));
    }
    let t = c.transaction()?;
    let s = sub(&t, id)?;
    let same_day: Option<(i64, i64, Option<i64>)> = t
        .query_row("SELECT id,eur_cents,share_bp FROM charges WHERE subscription_id=? AND source=? AND charged_on=?", params![id, BY_HAND, day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    let mut q = t.prepare("SELECT charged_on,due_on FROM charges WHERE subscription_id=? AND status<>'ignored' AND id<>?")?;
    let others = q
        .query_map(params![id, same_day.map_or(0, |x| x.0)], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<(NaiveDate, Option<NaiveDate>)>, _>>()?;
    drop(q);
    if let Some((on, _)) = others.iter().find(|(on, due)| near(*on, day) || due.is_some_and(|d| near(d, day))) {
        return Err(Error::conflict(format!("{} ya tiene apuntado el cobro del {}.", s.name, on.format("%d/%m/%Y"))));
    }
    let w = Days::new(WINDOW_DAYS as u64);
    let planned = s.due(day, day).first().copied().or_else(|| s.due(day - w, day + w).first().copied());
    if a.paid {
        let p = s.price_at(planned.unwrap_or(day));
        let eur = a.eur_cents.unwrap_or(p.eur_cents);
        // With another amount, only what was paid in euros is known.
        let (amount, currency) = if eur == p.eur_cents { (p.amount_cents, p.currency.as_str()) } else { (eur, "EUR") };
        if eur == 0 {
            return Err(Error::bad("Falta el importe."));
        }
        check_money(amount, currency, Some(eur))?;
        forget_skip(&t, id, day)?;
        if same_day.is_some_and(|x| x.1 == eur) {
            t.commit()?;
            return Ok(());
        }
        t.execute("DELETE FROM charges WHERE id=?", [same_day.map_or(0, |x| x.0)])?;
        t.execute(
            "INSERT INTO charges(subscription_id,due_on,charged_on,amount_cents,currency,eur_cents,descriptor,source,external_id,request,status,share_bp) VALUES(?,?,?,?,?,?,'Confirmado a mano',?,?,'','confirmed',?)",
            params![id, planned.unwrap_or(day), day, amount, currency, eur, BY_HAND, format!("{id}:{day}"), same_day.and_then(|x| x.2)],
        )?;
        log(&t, today, who, &format!("{} cobró {} el {}.", s.name, euros(eur), day.format("%d/%m/%Y")))?;
    } else {
        let due = planned.ok_or_else(|| Error::bad("Ese día no tenía ningún cobro previsto."))?;
        t.execute("DELETE FROM charges WHERE id=?", [same_day.map_or(0, |x| x.0)])?;
        if t.execute("INSERT OR IGNORE INTO skipped VALUES(?,?)", params![id, due])? > 0 {
            log(&t, today, who, &format!("{} no cobró el {}.", s.name, due.format("%d/%m/%Y")))?;
        }
    }
    t.commit()?;
    Ok(())
}
/// Removes the answer for a day: it goes back to expected and unconfirmed.
pub fn clear_answer(c: &mut Connection, today: NaiveDate, id: i64, day: NaiveDate) -> Res<()> {
    let t = c.transaction()?;
    let s = sub(&t, id)?;
    let gone = t.execute("DELETE FROM charges WHERE subscription_id=? AND source=? AND charged_on=?", params![id, BY_HAND, day])?;
    if gone + forget_skip(&t, id, day)? == 0 {
        return Err(Error::missing("Ese día no hay nada apuntado a mano."));
    }
    log(&t, today, Actor::Person, &format!("{} queda sin confirmar el {}.", s.name, day.format("%d/%m/%Y")))?;
    t.commit()?;
    Ok(())
}
fn skips(c: &Connection) -> Res<Vec<(i64, NaiveDate)>> {
    let mut q = c.prepare("SELECT subscription_id,due_on FROM skipped")?;
    let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(v)
}
fn forget_skip(t: &Connection, id: i64, day: NaiveDate) -> Res<usize> {
    let mut n = 0;
    for (_, due) in skips(t)?.into_iter().filter(|(s, due)| *s == id && near(*due, day)) {
        n += t.execute("DELETE FROM skipped WHERE subscription_id=? AND due_on=?", params![id, due])?;
    }
    Ok(n)
}

/// A nearby expected charge that has no real charge yet.
fn free_due(t: &Connection, s: &Sub, day: NaiveDate) -> Res<Option<NaiveDate>> {
    let w = Days::new(WINDOW_DAYS as u64);
    let taken = due_taken(t, s.id)?;
    Ok(s.due(day - w, day + w).into_iter().find(|d| !taken.iter().any(|x| near(*x, *d))))
}
fn drop_provisional(t: &Connection, s: &Sub) -> Res<()> {
    if s.estimated {
        t.execute("DELETE FROM prices WHERE subscription_id=?", [s.id])?;
    }
    Ok(())
}
/// The first real charge of an unconfirmed subscription sets its day, and it stops being provisional.
fn settle(t: &Connection, s: &Sub, charge: i64, day: NaiveDate) -> Res<()> {
    let mut q = t.prepare("SELECT due_on FROM charges WHERE subscription_id=? AND id<>? AND due_on IS NOT NULL AND status<>'ignored'")?;
    let others = q.query_map([s.id, charge], |r| r.get(0))?.collect::<Result<Vec<NaiveDate>, _>>()?;
    if s.estimated && !others.iter().any(|d| near(*d, day)) {
        t.execute("UPDATE charges SET due_on=? WHERE id=?", params![day, charge])?;
        t.execute("UPDATE subscriptions SET anchor=?,estimated=0 WHERE id=?", params![day, s.id])?;
    }
    Ok(())
}
fn due_taken(t: &Connection, id: i64) -> Res<Vec<NaiveDate>> {
    let mut q = t.prepare("SELECT due_on FROM charges WHERE subscription_id=? AND due_on IS NOT NULL AND status<>'ignored'")?;
    let v = q.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(v)
}
fn charge_result(c: &Connection, id: i64, repeated: bool) -> Res<Value> {
    Ok(c.query_row(
        "SELECT c.status,c.subscription_id,d.id,d.kind,d.resolution FROM charges c LEFT JOIN decisions d ON d.charge_id=c.id WHERE c.id=?",
        [id],
        |r| Ok(json!({"charge_id": id, "repeated": repeated, "status": r.get::<_, String>(0)?, "subscription_id": r.get::<_, Option<i64>>(1)?,
            "decision_id": r.get::<_, Option<i64>>(2)?, "decision_kind": r.get::<_, Option<String>>(3)?, "resolution": r.get::<_, Option<String>>(4)?})),
    )?)
}

// ---------- decisions ----------

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Resolution {
    /// Price rise: the new price applies from this charge. Off schedule: the charge is valid.
    Accept,
    /// The charge counts, but the expected price does not change.
    Once,
    /// The charge counts, and it is noted that the subscription must be cancelled.
    Cancel,
    Ignore,
    Assign { subscription_id: i64 },
    Create { subscription: SubInput },
}

pub fn resolve(c: &mut Connection, today: NaiveDate, id: i64, r: &Resolution) -> Res<()> {
    let t = c.transaction()?;
    let row = t
        .query_row(
            "SELECT d.kind,d.resolution,c.id,c.subscription_id,c.due_on,c.charged_on,c.amount_cents,c.currency,c.eur_cents,c.descriptor FROM decisions d JOIN charges c ON c.id=d.charge_id WHERE d.id=?",
            [id],
            |r| Ok(Pending { kind: r.get(0)?, done: r.get::<_, Option<String>>(1)?.is_some(), charge: r.get(2)?, sub: r.get(3)?, due: r.get(4)?, on: r.get(5)?, amount: r.get(6)?, currency: r.get(7)?, eur: r.get(8)?, descriptor: r.get(9)? }),
        )
        .optional()?
        .ok_or_else(|| Error::missing("Esa decisión no existe."))?;
    if row.done {
        return Err(Error::conflict("Ya estaba decidido."));
    }
    let (word, text) = apply(&t, &row, r)?;
    t.execute("UPDATE decisions SET resolution=? WHERE id=?", params![word, id])?;
    log(&t, today, Actor::Person, &text)?;
    t.commit()?;
    Ok(())
}
struct Pending {
    kind: String,
    done: bool,
    charge: i64,
    sub: Option<i64>,
    due: Option<NaiveDate>,
    on: NaiveDate,
    amount: i64,
    currency: String,
    eur: i64,
    descriptor: String,
}
fn apply(t: &Transaction, p: &Pending, r: &Resolution) -> Res<(&'static str, String)> {
    let confirm = || t.execute("UPDATE charges SET status='confirmed' WHERE id=?", [p.charge]);
    let link = |sid: i64| -> Res<String> {
        let s = sub(t, sid)?;
        let due = free_due(t, &s, p.on)?;
        t.execute("UPDATE charges SET subscription_id=?,due_on=?,status='confirmed' WHERE id=?", params![sid, due, p.charge])?;
        if s.match_text.is_empty() {
            t.execute("UPDATE subscriptions SET match_text=? WHERE id=?", params![p.descriptor.chars().take(80).collect::<String>(), sid])?;
        }
        Ok(s.name)
    };
    // The first real charge of a provisional one sets its amount and day.
    let adopt = |s: &Sub| -> Res<()> {
        if s.estimated {
            drop_provisional(t, s)?;
            set_price(t, s.id, p.on, p.amount, &p.currency, p.eur)?;
            settle(t, s, p.charge, p.on)?;
        }
        Ok(())
    };
    match (p.kind.as_str(), r, p.sub) {
        ("price_change", Resolution::Accept, Some(sid)) => {
            confirm()?;
            let s = sub(t, sid)?;
            drop_provisional(t, &s)?;
            set_price(t, sid, if s.estimated { p.on } else { p.due.unwrap_or(p.on) }, p.amount, &p.currency, p.eur)?;
            settle(t, &s, p.charge, p.on)?;
            Ok(("accept", format!("Has aceptado {} en {}.", euros(p.eur), s.name)))
        }
        ("price_change", Resolution::Once, Some(sid)) => {
            confirm()?;
            Ok(("once", format!("{}: solo cambia este cobro.", sub(t, sid)?.name)))
        }
        ("price_change", Resolution::Cancel, Some(sid)) => {
            confirm()?;
            t.execute("UPDATE subscriptions SET cancel_requested=1 WHERE id=?", [sid])?;
            Ok(("cancel", format!("Quieres darte de baja de {}.", sub(t, sid)?.name)))
        }
        ("unexpected", Resolution::Accept, Some(sid)) => {
            confirm()?;
            let s = sub(t, sid)?;
            adopt(&s)?;
            Ok(("accept", format!("Cobro de {} aceptado.", s.name)))
        }
        ("unknown", Resolution::Assign { subscription_id }, _) => {
            let s = sub(t, *subscription_id)?;
            link(s.id)?;
            adopt(&s)?;
            Ok(("assign", format!("El cobro era de {}.", s.name)))
        }
        ("unknown", Resolution::Create { subscription }, _) => {
            let sid = insert_sub(t, subscription)?;
            Ok(("create", format!("Has añadido {} desde un cobro.", link(sid)?)))
        }
        ("unknown" | "unexpected", Resolution::Ignore, _) => {
            t.execute("UPDATE charges SET status='ignored' WHERE id=?", [p.charge])?;
            Ok(("ignore", format!("Has descartado un cobro de {}.", euros(p.eur))))
        }
        _ => Err(Error::bad("Esa respuesta no vale para esta decisión.")),
    }
}

// ---------- reads ----------

/// A charge that has really left the account.
#[derive(Serialize)]
pub struct Paid {
    pub subscription_id: i64,
    pub day: NaiveDate,
    /// Your share, with the split of that time.
    pub cents: i64,
    pub full_cents: i64,
    /// Confirmed by the person, so it can be undone.
    pub by_hand: bool,
    #[serde(skip)]
    due: Option<NaiveDate>,
    #[serde(skip)]
    review: bool,
}
/// All charges made, oldest to newest. Unknown or off-schedule ones wait for the person to decide.
fn paid(c: &Connection) -> Res<Vec<Paid>> {
    let mut q = c.prepare("SELECT c.subscription_id,c.due_on,c.charged_on,c.eur_cents,c.status,c.source,COALESCE(c.share_bp,s.share_bp) FROM charges c JOIN subscriptions s ON s.id=c.subscription_id WHERE c.status='confirmed' OR (c.status='review' AND c.due_on IS NOT NULL) ORDER BY c.charged_on,c.id")?;
    let v = q
        .query_map([], |r| {
            let full = r.get(3)?;
            Ok(Paid { subscription_id: r.get(0)?, due: r.get(1)?, day: r.get(2)?, full_cents: full, cents: share(full, r.get(6)?),
                review: r.get::<_, String>(4)? == "review", by_hand: r.get::<_, String>(5)? == BY_HAND })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

#[derive(Serialize, Clone)]
pub struct Event {
    pub day: NaiveDate,
    pub subscription_id: i64,
    /// Your share and the full charge, the one that reaches the card.
    pub cents: i64,
    pub full_cents: i64,
    /// charged, review (charged but undecided), passed (unconfirmed), skipped (not charged) or expected
    pub status: &'static str,
}

/// Real charges plus the expected ones that do not have one yet, between two dates.
pub fn events(c: &Connection, today: NaiveDate, from: NaiveDate, to: NaiveDate) -> Res<Vec<Event>> {
    let all = subs(c)?;
    let (charges, skipped) = (paid(c)?, skips(c)?);
    let mut out = vec![];
    for s in &all {
        let real: Vec<_> = charges.iter().filter(|x| x.subscription_id == s.id).collect();
        for x in &real {
            if (from..=to).contains(&x.day) {
                out.push(Event { day: x.day, subscription_id: s.id, cents: x.cents, full_cents: x.full_cents, status: if x.review { "review" } else { "charged" } });
            }
        }
        for d in s.due(from, to) {
            if !real.iter().any(|x| x.due.is_some_and(|due| near(due, d))) {
                let gone = skipped.iter().any(|(id, due)| *id == s.id && near(*due, d));
                let full = if gone { 0 } else { s.price_at(d).eur_cents };
                out.push(Event { day: d, subscription_id: s.id, cents: s.mine(full), full_cents: full, status: if gone { "skipped" } else if d < today { "passed" } else { "expected" } });
            }
        }
    }
    out.sort_by_key(|e| (e.day, -e.cents));
    Ok(out)
}

/// Expected charges from the last seven days, today included, that the person has neither confirmed nor denied.
/// Older ones stay in the web app: the bot must not ask about past months.
pub fn unanswered(c: &Connection, today: NaiveDate) -> Res<Value> {
    let all = subs(c)?;
    let v: Vec<Value> = events(c, today, today - Days::new(7), today)?
        .iter()
        .filter(|e| matches!(e.status, "passed" | "expected"))
        .map(|e| {
            let s = all.iter().find(|s| s.id == e.subscription_id).expect("todo evento viene de una suscripción");
            json!({"subscription_id": s.id, "name": s.name, "day": e.day, "eur_cents": e.full_cents, "mine_cents": e.cents})
        })
        .collect();
    Ok(v.into())
}

/// Everything the web app draws, with a calendar from one year back to two ahead.
pub fn overview(c: &Connection, today: NaiveDate) -> Res<Value> {
    let first = today - Days::new(today.day0() as u64);
    let (from, to) = (first - Months::new(12), first + Months::new(24) - Days::new(1));
    let all = subs(c)?;
    let far = today + Months::new(61);
    let ahead: Vec<Event> = events(c, today, today, far)?.into_iter().filter(|e| e.status == "expected").collect();
    let next = |id: i64| ahead.iter().find(|e| e.subscription_id == id);

    let subs_json: Vec<Value> = all
        .iter()
        .map(|s| {
            let mine = s.mine(s.price_at(today).eur_cents);
            let mut v = serde_json::to_value(s).expect("Sub siempre es serializable");
            let p = s.price_at(today);
            v["amount_cents"] = json!(p.amount_cents);
            v["currency"] = json!(p.currency);
            v["eur_cents"] = json!(p.eur_cents);
            v["mine_cents"] = json!(mine);
            v["month_cents"] = json!(per_month(s.year(today), 12));
            v["year_cents"] = json!(s.year(today));
            v["free"] = json!(s.free(today));
            v["active"] = json!(s.active(today));
            v["next_on"] = json!(next(s.id).map(|e| e.day));
            v
        })
        .collect();
    let year_total: i64 = all.iter().filter(|s| s.active(today)).map(|s| s.year(today)).sum();

    let mut q = c.prepare("SELECT id,name,color,ink FROM sectors ORDER BY position")?;
    let sectors = q
        .query_map([], |r| Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "color": r.get::<_, String>(2)?, "ink": r.get::<_, String>(3)?})))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut q = c.prepare("SELECT day,actor,text FROM activity ORDER BY id DESC LIMIT 12")?;
    let activity = q
        .query_map([], |r| Ok(json!({"day": r.get::<_, String>(0)?, "actor": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?})))?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(json!({
        "today": today, "from": from, "to": to, "subscriptions": subs_json, "sectors": sectors,
        "month_cents": per_month(year_total, 12), "year_cents": year_total,
        "events": events(c, today, from, to)?, "paid": paid(c)?, "notices": notices(c, today, &all, &ahead)?,
        "decisions": decisions(c)?, "activity": activity,
    }))
}

/// What deserves a notice at the top: everything left this month, the coming week and whatever does not arrive every month.
fn notices(c: &Connection, today: NaiveDate, all: &[Sub], ahead: &[Event]) -> Res<Vec<Value>> {
    let mut q = c.prepare("SELECT key FROM dismissed")?;
    let gone = q.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    let mut out = vec![];
    for e in ahead {
        let s = all.iter().find(|s| s.id == e.subscription_id).expect("todo evento viene de una suscripción");
        let days = (e.day - today).num_days();
        let this_month = (e.day.year(), e.day.month()) == (today.year(), today.month());
        let kind = match (s.cancel_requested, s.every_months > 1) {
            (true, _) if days <= 31 => "cancel",
            // The first charge after the trial: decide before it whether to continue.
            _ if s.trial && e.day == s.anchor => if days <= 30 { "renew" } else { continue },
            (_, true) if this_month || days <= 30 => "periodic",
            (_, false) if this_month || days <= 7 => "soon",
            _ => continue,
        };
        let key = format!("{kind}:{}:{}", s.id, e.day);
        if !gone.contains(&key) {
            out.push((kind != "cancel" && kind != "renew", json!({"key": key, "kind": kind, "subscription_id": s.id, "day": e.day, "days": days, "cents": e.cents, "full_cents": e.full_cents, "this_month": this_month})));
        }
    }
    out.sort_by_key(|x| x.0);
    Ok(out.into_iter().map(|x| x.1).collect())
}
pub fn dismiss(c: &Connection, key: &str) -> Res<()> {
    if key.len() > 60 {
        return Err(Error::bad("Ese aviso no existe."));
    }
    c.execute("INSERT OR IGNORE INTO dismissed VALUES(?)", [key])?;
    Ok(())
}
/// Undoes `dismiss`: the notice shows again if it is still due.
pub fn restore_notice(c: &Connection, key: &str) -> Res<()> {
    c.execute("DELETE FROM dismissed WHERE key=?", [key])?;
    Ok(())
}
pub fn decisions(c: &Connection) -> Res<Vec<Value>> {
    let mut q = c.prepare("SELECT d.id,d.kind,d.previous_cents,c.subscription_id,c.charged_on,c.eur_cents,c.amount_cents,c.currency,c.descriptor FROM decisions d JOIN charges c ON c.id=d.charge_id WHERE d.resolution IS NULL ORDER BY d.id")?;
    let v = q
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "previous_cents": r.get::<_, Option<i64>>(2)?, "subscription_id": r.get::<_, Option<i64>>(3)?,
                "charged_on": r.get::<_, String>(4)?, "eur_cents": r.get::<_, i64>(5)?, "amount_cents": r.get::<_, i64>(6)?, "currency": r.get::<_, String>(7)?, "descriptor": r.get::<_, String>(8)?}))
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}
