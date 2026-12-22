use axum::{body::Body, http::{Request, StatusCode}, Router};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use subs::{auth::{Access, Password, WebAuth}, router, store, App};
use tower::ServiceExt;

const TOKEN: &str = "test-token-with-more-than-32-letters";

fn app(web: WebAuth, bot: Option<&str>) -> Router {
    router(Arc::new(App {
        db: Mutex::new(store::open(":memory:").unwrap()), web, bot_token: bot.map(Into::into), tz: chrono_tz::Europe::Madrid,
        fixed_today: Some("2026-12-22".parse().unwrap()),
    }), "/no-existe")
}
fn open_app() -> Router {
    app(WebAuth::Open, Some(TOKEN))
}
async fn call(a: &Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let r = Request::builder().method(method).uri(path).header("content-type", "application/json").header("authorization", format!("Bearer {TOKEN}"))
        .body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) }).unwrap();
    let r = a.clone().oneshot(r).await.unwrap();
    let s = r.status();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}
fn sub(name: &str, cents: i64, every: u32, anchor: &str) -> Value {
    json!({"name": name, "icon": "", "color": "#112233", "ink": "#FFFFFF", "sector_id": "ocio", "every_months": every, "anchor": anchor,
        "amount_cents": cents, "currency": "EUR", "match_text": name})
}
async fn add(a: &Router, v: Value) -> i64 {
    let (s, r) = call(a, "POST", "/api/subscriptions", v).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    r["id"].as_i64().unwrap()
}
fn charge(id: &str, text: &str, cents: i64, on: &str) -> Value {
    json!({"source": "banco", "external_id": id, "charged_on": on, "amount_cents": cents, "currency": "EUR", "descriptor": text})
}
async fn overview(a: &Router) -> Value {
    call(a, "GET", "/api/overview", Value::Null).await.1
}
fn events<'a>(o: &'a Value, month: &str) -> Vec<&'a Value> {
    o["events"].as_array().unwrap().iter().filter(|e| e["day"].as_str().unwrap().starts_with(month)).collect()
}

#[tokio::test]
async fn prorates_and_lists_real_charges() {
    let a = open_app();
    add(&a, sub("Fibra", 1830, 1, "2026-12-04")).await;
    add(&a, sub("Musica", 1800, 6, "2026-12-15")).await;
    add(&a, sub("Dominio", 1000, 12, "2026-12-01")).await;
    let o = overview(&a).await;
    assert_eq!(o["year_cents"], 1830 * 12 + 3600 + 1000);
    assert_eq!(o["month_cents"], 2213);
    assert_eq!(events(&o, "2027-06").iter().map(|e| e["cents"].as_i64().unwrap()).sum::<i64>(), 3630);
    assert_eq!(events(&o, "2027-12").len(), 3);
    assert_eq!((o["from"].as_str(), o["to"].as_str()), (Some("2025-12-01"), Some("2028-11-30")));
}

#[tokio::test]
async fn repeated_charge_is_stored_once() {
    let a = open_app();
    add(&a, sub("Netflix", 1399, 1, "2026-12-08")).await;
    let c = charge("m1", "NETFLIX.COM ES", 1399, "2026-12-09");
    let (_, one) = call(&a, "POST", "/bot/charges", c.clone()).await;
    assert_eq!(one["status"], "confirmed");
    let (_, two) = call(&a, "POST", "/bot/charges", c).await;
    assert_eq!((two["repeated"].clone(), two["charge_id"].clone()), (json!(true), one["charge_id"].clone()));
    let (s, _) = call(&a, "POST", "/bot/charges", charge("m1", "NETFLIX.COM ES", 1499, "2026-12-09")).await;
    assert_eq!(s, StatusCode::CONFLICT);
    // The same charge seen through another source is not added without asking.
    let (_, other) = call(&a, "POST", "/bot/charges", charge("m2", "NETFLIX.COM ES", 1399, "2026-12-09")).await;
    assert_eq!(other["decision_kind"], "unexpected");
    let o = overview(&a).await;
    let dec = events(&o, "2026-12");
    assert_eq!((dec.len(), dec[0]["cents"].clone(), dec[0]["status"].clone()), (1, json!(1399), json!("charged")));
}

#[tokio::test]
async fn price_rise_waits_for_the_person() {
    let a = open_app();
    let id = add(&a, sub("Netflix", 1299, 1, "2026-10-08")).await;
    let (_, r) = call(&a, "POST", "/bot/charges", charge("m1", "NETFLIX", 1399, "2026-12-08")).await;
    assert_eq!(r["decision_kind"], "price_change");
    let path = format!("/api/decisions/{}", r["decision_id"]);
    assert_eq!(overview(&a).await["subscriptions"][0]["eur_cents"], 1299);
    assert_eq!(call(&a, "POST", &path, json!({"action": "ignore"})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&a, "POST", &path, json!({"action": "accept"})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&a, "POST", &path, json!({"action": "accept"})).await.0, StatusCode::CONFLICT);
    let o = overview(&a).await;
    assert_eq!(o["subscriptions"][0]["eur_cents"], 1399);
    assert_eq!(events(&o, "2026-11")[0]["cents"], 1299);
    assert_eq!(events(&o, "2027-01")[0]["cents"], 1399);
    // With history, it is not deleted unless asked: it can be cancelled instead.
    assert_eq!(call(&a, "DELETE", &format!("/api/subscriptions/{id}"), Value::Null).await.0, StatusCode::CONFLICT);
    assert_eq!(call(&a, "PUT", &format!("/api/subscriptions/{id}/active"), json!({"active": false})).await.0, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    assert!(events(&o, "2027-01").is_empty());
    assert_eq!(o["year_cents"], 0);
}

#[tokio::test]
async fn deleting_with_charges_takes_only_its_own() {
    let a = open_app();
    let gone = add(&a, sub("Netflix", 1299, 1, "2026-10-08")).await;
    add(&a, sub("Spotify", 1099, 1, "2026-12-10")).await;
    call(&a, "POST", "/bot/charges", charge("m1", "NETFLIX", 1299, "2026-11-08")).await;
    let (_, r) = call(&a, "POST", "/bot/charges", charge("m2", "NETFLIX", 1399, "2026-12-08")).await;
    assert_eq!(r["decision_kind"], "price_change");
    call(&a, "POST", "/bot/charges", charge("m3", "SPOTIFY", 1099, "2026-12-10")).await;
    let path = format!("/api/subscriptions/{gone}");
    for q in ["", "?with_charges=false"] {
        assert_eq!(call(&a, "DELETE", &format!("{path}{q}"), Value::Null).await.0, StatusCode::CONFLICT);
    }
    assert_eq!(overview(&a).await["paid"].as_array().unwrap().len(), 3);
    assert_eq!(call(&a, "DELETE", &format!("{path}?with_charges=true"), Value::Null).await.0, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    let left = |k: &str| o[k].as_array().unwrap().len();
    assert_eq!((left("subscriptions"), left("paid"), left("decisions")), (1, 1, 0));
    assert_eq!(o["paid"][0]["cents"], 1099);
    assert_eq!(call(&a, "DELETE", &format!("{path}?with_charges=true"), Value::Null).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn unknown_charge_becomes_a_subscription() {
    let a = open_app();
    let (_, r) = call(&a, "POST", "/bot/charges", charge("m1", "PADDLE NOTEAPP", 600, "2026-12-19")).await;
    assert_eq!(r["decision_kind"], "unknown");
    assert!(events(&overview(&a).await, "2026-12").is_empty());
    let mut s = sub("NoteApp", 600, 1, "2026-12-19");
    s["match_text"] = json!("");
    let (st, _) = call(&a, "POST", &format!("/api/decisions/{}", r["decision_id"]), json!({"action": "create", "subscription": s})).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    assert_eq!(o["subscriptions"][0]["match_text"], "PADDLE NOTEAPP");
    assert_eq!(events(&o, "2026-12").len(), 1);
}

#[tokio::test]
async fn provisional_data_can_be_missing_and_is_fixed_by_edit_or_charge() {
    let a = open_app();
    assert_eq!(call(&a, "POST", "/api/subscriptions", sub("Nube", 0, 1, "2026-12-01")).await.0, StatusCode::BAD_REQUEST);
    let mut nube = sub("Nube", 0, 1, "2026-12-05");
    nube["estimated"] = json!(true);
    let id = add(&a, nube.clone()).await;
    // Editing: a corrected amount applies from the start, not from today.
    nube["amount_cents"] = json!(299);
    assert_eq!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), nube).await.0, StatusCode::NO_CONTENT);
    assert_eq!(events(&overview(&a).await, "2026-12")[0]["cents"], 299);
    // A real charge before the assumed day and with another amount: accepting it sets both day and amount.
    let (_, r) = call(&a, "POST", "/bot/charges", charge("m1", "NUBE", 999, "2026-12-02")).await;
    assert_eq!(r["decision_kind"], "price_change");
    call(&a, "POST", &format!("/api/decisions/{}", r["decision_id"]), json!({"action": "accept"})).await;
    let o = overview(&a).await;
    let s = &o["subscriptions"][0];
    assert_eq!((s["estimated"].clone(), s["eur_cents"].clone(), s["next_on"].clone()), (json!(false), json!(999), json!("2027-01-02")));
    assert_eq!(events(&o, "2026-12").len(), 1);
}

#[tokio::test]
async fn provisional_far_charge_and_its_duplicate() {
    let a = open_app();
    let mut s = sub("Chat", 1830, 1, "2026-12-01");
    s["estimated"] = json!(true);
    add(&a, s).await;
    let mut ids = vec![];
    for id in ["m1", "m2"] {
        let (_, r) = call(&a, "POST", "/bot/charges", charge(id, "CHAT", 1920, "2026-12-16")).await;
        assert_eq!(r["decision_kind"], "unexpected");
        ids.push(r["decision_id"].clone());
    }
    for (d, act) in ids.iter().zip(["accept", "ignore"]) {
        assert_eq!(call(&a, "POST", &format!("/api/decisions/{d}"), json!({"action": act})).await.0, StatusCode::NO_CONTENT);
    }
    let o = overview(&a).await;
    assert_eq!(o["subscriptions"][0]["next_on"], "2027-01-16");
    assert_eq!(events(&o, "2026-12").iter().map(|e| e["cents"].as_i64().unwrap()).collect::<Vec<_>>(), [1920]);
}

#[tokio::test]
async fn every_charge_left_this_month_has_its_notice() {
    let a = open_app();
    add(&a, sub("Mañana", 1911, 1, "2026-12-23")).await;
    add(&a, sub("Fin de mes", 299, 1, "2026-12-31")).await;
    add(&a, sub("Semestral de enero", 2099, 6, "2027-01-10")).await;
    add(&a, sub("Mensual de enero", 1000, 1, "2026-12-10")).await;
    let o = overview(&a).await;
    assert_eq!(o["notices"].as_array().unwrap().iter().map(|n| n["day"].as_str().unwrap()).collect::<Vec<_>>(), ["2026-12-23", "2026-12-31", "2027-01-10"]);
}

#[tokio::test]
async fn notices_can_be_dismissed() {
    let a = open_app();
    add(&a, sub("Anual", 7199, 12, "2025-12-28")).await;
    add(&a, sub("Lejana", 1000, 1, "2026-12-10")).await;
    let o = overview(&a).await;
    assert_eq!(o["notices"].as_array().unwrap().len(), 1);
    assert_eq!(o["notices"][0]["full_cents"], o["subscriptions"][0]["eur_cents"]);
    assert_eq!(call(&a, "POST", "/api/notices/dismiss", json!({"key": o["notices"][0]["key"]})).await.0, StatusCode::NO_CONTENT);
    assert!(overview(&a).await["notices"].as_array().unwrap().is_empty());
    assert_eq!(call(&a, "DELETE", "/api/notices/dismiss", json!({"key": o["notices"][0]["key"]})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(overview(&a).await["notices"], o["notices"]);
}

#[tokio::test]
async fn doors_are_closed() {
    let raw = |p: &'static str, m: &'static str, auth: &'static str| Request::builder().method(m).uri(p).header("authorization", auth).body(Body::empty()).unwrap();
    let empty = serde_json::from_value(json!({"keys": []})).unwrap();
    let a = app(WebAuth::Access(Access::with_keys("equipo.cloudflareaccess.com", "aud".into(), empty)), None);
    for (p, m) in [("/api/overview", "GET"), ("/api/subscriptions/1", "DELETE")] {
        assert_eq!(a.clone().oneshot(raw(p, m, "")).await.unwrap().status(), StatusCode::FORBIDDEN, "{p}");
    }
    // Without a configured token there is no bot, not even with an empty token.
    for auth in ["", "Bearer ", "Bearer x"] {
        for (p, m) in [("/bot/subscriptions", "GET"), ("/bot/charges", "POST"), ("/mcp", "POST")] {
            assert_eq!(a.clone().oneshot(raw(p, m, auth)).await.unwrap().status(), StatusCode::UNAUTHORIZED, "{p}");
        }
    }
    let mut r = raw("/api/overview", "GET", "");
    r.headers_mut().insert("cf-access-jwt-assertion", "a.b.c".parse().unwrap());
    assert_eq!(a.oneshot(r).await.unwrap().status(), StatusCode::FORBIDDEN);
    // The bot token does not open the web app.
    let empty = serde_json::from_value(json!({"keys": []})).unwrap();
    let a = app(WebAuth::Access(Access::with_keys("equipo.cloudflareaccess.com", "aud".into(), empty)), Some(TOKEN));
    assert_eq!(call(&a, "GET", "/bot/subscriptions", Value::Null).await.0, StatusCode::OK);
    assert_eq!(call(&a, "GET", "/api/overview", Value::Null).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn mcp_records_but_cannot_decide() {
    let a = open_app();
    add(&a, sub("Netflix", 1399, 1, "2026-12-08")).await;
    let rpc = |m: &str, p: Value| json!({"jsonrpc": "2.0", "id": 1, "method": m, "params": p});
    let (_, l) = call(&a, "POST", "/mcp", rpc("tools/list", json!({}))).await;
    assert_eq!(l["result"]["tools"].as_array().unwrap().len(), 6);
    let (_, r) = call(&a, "POST", "/mcp", rpc("tools/call", json!({"name": "registrar_cobro", "arguments": charge("m1", "NETFLIX", 1399, "2026-12-08")}))).await;
    assert_eq!(r["result"]["isError"], false);
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("confirmed"));
    let (_, r) = call(&a, "POST", "/mcp", rpc("tools/call", json!({"name": "resolver", "arguments": {}}))).await;
    assert_eq!(r["error"]["code"], -32602);
}

/// Key pair made up for this test: it opens nothing.
#[tokio::test]
async fn access_pass_must_be_ours_and_current() {
    use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
    let keys = serde_json::from_str(include_str!("test-only.jwks.json")).unwrap();
    let a = app(WebAuth::Access(Access::with_keys("equipo.cloudflareaccess.com", "aud".into(), keys)), None);
    let now = chrono::Utc::now().timestamp();
    let pass = |aud: &str, iss: &str, exp: i64, alg: Algorithm| {
        let mut h = Header::new(alg);
        h.kid = Some("k1".into());
        let key = if alg == Algorithm::HS256 { EncodingKey::from_secret(b"x") } else { EncodingKey::from_rsa_pem(include_bytes!("test-only.pem")).unwrap() };
        encode(&h, &json!({"aud": [aud], "iss": iss, "exp": exp}), &key).unwrap()
    };
    let ours = "https://equipo.cloudflareaccess.com";
    for (token, want) in [
        (pass("aud", ours, now + 600, Algorithm::RS256), StatusCode::OK),
        (pass("otra-app", ours, now + 600, Algorithm::RS256), StatusCode::FORBIDDEN),
        (pass("aud", "https://otro.cloudflareaccess.com", now + 600, Algorithm::RS256), StatusCode::FORBIDDEN),
        (pass("aud", ours, now - 600, Algorithm::RS256), StatusCode::FORBIDDEN),
        (pass("aud", ours, now + 600, Algorithm::HS256), StatusCode::FORBIDDEN),
    ] {
        let r = Request::builder().uri("/api/overview").header("cf-access-jwt-assertion", token).body(Body::empty()).unwrap();
        assert_eq!(a.clone().oneshot(r).await.unwrap().status(), want);
    }
}

#[tokio::test]
async fn half_shares_do_not_drift_over_a_year() {
    let a = open_app();
    let mut s = sub("Gimnasio", 3499, 1, "2026-12-05");
    s["share_bp"] = json!(5000);
    add(&a, s).await;
    let o = overview(&a).await;
    assert_eq!((o["year_cents"].clone(), o["month_cents"].clone()), (json!(20994), json!(1750)));
}

#[tokio::test]
async fn free_trial_counts_nothing_and_asks_before_it_ends() {
    let on = |day: &str| router(Arc::new(App { db: Mutex::new(store::open(":memory:").unwrap()), web: WebAuth::Open, bot_token: Some(TOKEN.into()), tz: chrono_tz::Europe::Madrid, fixed_today: Some(day.parse().unwrap()) }), "/no-existe");
    let mut s = sub("Asistente", 0, 1, "2027-03-04");
    s["trial"] = json!(true);
    for (day, notice) in [("2026-12-22", None), ("2027-02-02", Some("renew")), ("2027-03-04", Some("renew"))] {
        let a = on(day);
        add(&a, s.clone()).await;
        let o = overview(&a).await;
        assert_eq!(o["notices"][0]["kind"].as_str(), notice, "{day}");
        assert_eq!(o["year_cents"], 0);
    }
    // With a price: zero while it is free, and it counts from the first paid day.
    s["amount_cents"] = json!(2000);
    for (day, year) in [("2027-03-03", 0), ("2027-03-04", 24000)] {
        let a = on(day);
        add(&a, s.clone()).await;
        assert_eq!(overview(&a).await["year_cents"], year, "{day}");
    }
}

#[tokio::test]
async fn announced_price_waits_for_its_day() {
    let a = open_app();
    let id = add(&a, sub("Anual", 11000, 12, "2026-11-24")).await;
    let mut v = sub("Anual", 22000, 12, "2026-11-24");
    v["price_from"] = json!("2027-11-24");
    assert!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), v).await.0.is_success());
    let o = overview(&a).await;
    assert_eq!(o["year_cents"], 11000);
    assert_eq!((events(&o, "2026-11")[0]["cents"].clone(), events(&o, "2027-11")[0]["cents"].clone()), (json!(11000), json!(22000)));
    assert_eq!(o["activity"][0]["text"], "Anual pasa de 110,00 € a 220,00 € el 24/11/2027.");
}

#[tokio::test]
async fn price_fixed_before_the_first_charge_stays() {
    let a = open_app();
    let id = add(&a, sub("Chat", 1900, 1, "2026-12-23")).await;
    let mut v = sub("Chat", 2000, 1, "2026-12-23");
    v["price_from"] = json!("2026-12-22");
    assert!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), v).await.0.is_success());
    let o = overview(&a).await;
    assert_eq!(o["month_cents"], 2000);
    assert_eq!((events(&o, "2026-12")[0]["cents"].clone(), events(&o, "2027-01")[0]["cents"].clone()), (json!(2000), json!(2000)));
}

#[tokio::test]
async fn assigning_a_charge_completes_a_provisional_one() {
    let a = open_app();
    let mut v = sub("Gimnasio", 0, 1, "2026-12-01");
    v["estimated"] = json!(true);
    let id = add(&a, v.clone()).await;
    v["currency"] = json!("euros");
    assert_eq!(call(&a, "POST", "/api/subscriptions", v).await.0, StatusCode::BAD_REQUEST);
    let (_, c) = call(&a, "POST", "/bot/charges", charge("g", "RECIBO 0042 FIT", 3499, "2026-12-15")).await;
    let (s, r) = call(&a, "POST", &format!("/api/decisions/{}", c["decision_id"]), json!({"action": "assign", "subscription_id": id})).await;
    assert!(s.is_success(), "{r}");
    let o = overview(&a).await;
    let s = &o["subscriptions"][0];
    assert_eq!((s["month_cents"].clone(), s["estimated"].clone(), s["next_on"].clone()), (json!(3499), json!(false), json!("2027-01-15")));
    assert_eq!(events(&o, "2026-12").len(), 1);
}

async fn say(a: &Router, id: i64, day: &str, body: Value) -> StatusCode {
    let method = if body.is_null() { "DELETE" } else { "PUT" };
    call(a, method, &format!("/api/subscriptions/{id}/charges/{day}"), body).await.0
}
fn spent(o: &Value) -> i64 {
    o["paid"].as_array().unwrap().iter().map(|p| p["cents"].as_i64().unwrap()).sum()
}

#[tokio::test]
async fn only_confirmed_charges_are_spent_and_can_be_undone() {
    let a = open_app();
    let mut s = sub("Gimnasio", 3499, 1, "2026-11-14");
    s["share_bp"] = json!(5000);
    let id = add(&a, s).await;
    let o = overview(&a).await;
    assert_eq!((spent(&o), events(&o, "2026-12")[0]["status"].clone()), (0, json!("passed")));
    // Split cost: the full charge is shown next to your share.
    assert_eq!((events(&o, "2026-12")[0]["full_cents"].clone(), events(&o, "2026-12")[0]["cents"].clone()), (json!(3499), json!(1750)));

    for _ in 0..2 {
        assert_eq!(say(&a, id, "2026-12-14", json!({"paid": true})).await, StatusCode::NO_CONTENT);
    }
    let o = overview(&a).await;
    assert_eq!(o["paid"], json!([{"subscription_id": id, "day": "2026-12-14", "cents": 1750, "full_cents": 3499, "by_hand": true}]));
    assert_eq!((events(&o, "2026-12").len(), events(&o, "2026-12")[0]["status"].clone()), (1, json!("charged")));

    // Another amount corrects that charge, not the price.
    assert_eq!(say(&a, id, "2026-12-14", json!({"paid": true, "eur_cents": 3000})).await, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    assert_eq!((spent(&o), o["subscriptions"][0]["eur_cents"].clone()), (1500, json!(3499)));
    assert_eq!((events(&o, "2026-12")[0]["full_cents"].clone(), events(&o, "2027-01")[0]["full_cents"].clone()), (json!(3000), json!(3499)));

    // "No" replaces "yes", does not add up and is not pending again.
    assert_eq!(say(&a, id, "2026-12-14", json!({"paid": false})).await, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    assert_eq!((spent(&o), events(&o, "2026-12")[0]["status"].clone(), events(&o, "2026-12")[0]["cents"].clone()), (0, json!("skipped"), json!(0)));
    assert_eq!(say(&a, id, "2026-12-14", json!({"paid": true})).await, StatusCode::NO_CONTENT);
    assert_eq!(spent(&overview(&a).await), 1750);

    assert_eq!(say(&a, id, "2026-12-14", Value::Null).await, StatusCode::NO_CONTENT);
    let o = overview(&a).await;
    assert_eq!((spent(&o), events(&o, "2026-12")[0]["status"].clone()), (0, json!("passed")));
    assert_eq!(say(&a, id, "2026-12-14", Value::Null).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hand_answers_have_limits() {
    let a = open_app();
    let id = add(&a, sub("Netflix", 1399, 1, "2026-12-08")).await;
    assert_eq!(say(&a, id, "2026-12-23", json!({"paid": true})).await, StatusCode::BAD_REQUEST);
    assert_eq!(say(&a, id, "2026-10-08", json!({"paid": false})).await, StatusCode::BAD_REQUEST);
    assert_eq!(say(&a, id, "2026-12-08", json!({"paid": true, "eur_cents": 0})).await, StatusCode::BAD_REQUEST);
    assert_eq!(say(&a, id, "2026-12-08", json!({"paid": true, "eur_cents": -5})).await, StatusCode::BAD_REQUEST);
    assert_eq!(say(&a, 99, "2026-12-08", json!({"paid": true})).await, StatusCode::NOT_FOUND);
    // A charge from before it was added can be recorded.
    assert_eq!(say(&a, id, "2026-10-08", json!({"paid": true, "eur_cents": 1299})).await, StatusCode::NO_CONTENT);
    // Recording the same charge twice does not duplicate it.
    assert_eq!(say(&a, id, "2026-10-09", json!({"paid": true})).await, StatusCode::CONFLICT);
    // What came from the bank is not edited by hand.
    call(&a, "POST", "/bot/charges", charge("m1", "NETFLIX", 1399, "2026-12-08")).await;
    for body in [json!({"paid": true}), json!({"paid": false})] {
        assert_eq!(say(&a, id, "2026-12-08", body).await, StatusCode::CONFLICT);
    }
    assert_eq!(say(&a, id, "2026-12-08", Value::Null).await, StatusCode::NOT_FOUND);
    assert_eq!(spent(&overview(&a).await), 1299 + 1399);
    let mut c = charge("m2", "NETFLIX", 1399, "2026-12-08");
    for source in ["manual", "MANUAL", " Manual "] {
        c["source"] = json!(source);
        assert_eq!(call(&a, "POST", "/bot/charges", c.clone()).await.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_new_share_does_not_rewrite_what_was_paid() {
    let a = open_app();
    let mut s = sub("Gimnasio", 3000, 1, "2026-11-14");
    s["share_bp"] = json!(5000);
    let id = add(&a, s.clone()).await;
    say(&a, id, "2026-11-14", json!({"paid": true})).await;
    s["share_bp"] = json!(10000);
    assert_eq!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), s).await.0, StatusCode::NO_CONTENT);
    say(&a, id, "2026-12-14", json!({"paid": true})).await;
    let o = overview(&a).await;
    assert_eq!((spent(&o), events(&o, "2026-11")[0]["cents"].clone()), (1500 + 3000, json!(1500)));
    // Correcting the amount does not change the split of that time either.
    say(&a, id, "2026-11-14", json!({"paid": true, "eur_cents": 2800})).await;
    assert_eq!(spent(&overview(&a).await), 1400 + 3000);
}

#[tokio::test]
async fn bot_asks_only_about_recent_unanswered_days() {
    let a = open_app();
    let tool = |n: &str, args: Value| json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": n, "arguments": args}});
    let ask = || async {
        let (_, r) = call(&a, "POST", "/mcp", tool("cobros_por_confirmar", json!({}))).await;
        serde_json::from_str::<Value>(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    assert_eq!(ask().await, json!([]));
    let mut s = sub("Hoy", 1000, 1, "2026-11-22");
    s["share_bp"] = json!(5000);
    let today = add(&a, s).await;
    let past = add(&a, sub("Hace una semana", 500, 1, "2026-12-15")).await;
    add(&a, sub("Hace ocho dias", 500, 1, "2026-12-14")).await;
    add(&a, sub("Manana", 500, 1, "2026-12-23")).await;
    let q = ask().await;
    assert_eq!(q.as_array().unwrap().len(), 2);
    assert_eq!(q[1], json!({"subscription_id": today, "name": "Hoy", "day": "2026-12-22", "eur_cents": 1000, "mine_cents": 500}));

    let typo = json!({"subscription_id": today, "day": "2026-12-22", "paid": true, "amount_cents": 4500});
    assert_eq!(call(&a, "POST", "/mcp", tool("responder_cobro", typo)).await.1["result"]["isError"], true);
    assert_eq!(ask().await.as_array().unwrap().len(), 2);
    for (id, day, paid) in [(today, "2026-12-22", true), (past, "2026-12-15", false)] {
        let (_, r) = call(&a, "POST", "/mcp", tool("responder_cobro", json!({"subscription_id": id, "day": day, "paid": paid}))).await;
        assert_eq!(r["result"]["isError"], false, "{r}");
    }
    assert_eq!(ask().await, json!([]));
    let o = overview(&a).await;
    assert_eq!((spent(&o), o["activity"][0]["actor"].clone()), (500, json!("bot")));
    let (_, r) = call(&a, "POST", "/mcp", tool("responder_cobro", json!({"subscription_id": today}))).await;
    assert_eq!(r["result"]["isError"], true);
}

/// The database published before this version has no column for the split.
#[test]
fn opens_an_older_database_twice() {
    let dir = std::env::temp_dir().join(format!("subs-antigua-{}.db", std::process::id()));
    let path = dir.to_str().unwrap();
    store::open(path).unwrap().execute_batch("ALTER TABLE charges DROP COLUMN share_bp; DROP TABLE skipped; DROP TABLE session_key;").unwrap();
    for _ in 0..2 {
        store::open(path).unwrap().prepare("SELECT share_bp FROM charges").unwrap();
    }
    std::fs::remove_file(path).unwrap();
}

async fn knock(a: &Router, method: &str, path: &str, cookie: &str, https: bool, body: Value) -> (StatusCode, String) {
    let mut r = Request::builder().method(method).uri(path).header("content-type", "application/json").header("cookie", cookie);
    if https {
        r = r.header("x-forwarded-proto", "https");
    }
    let r = a.clone().oneshot(r.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    (r.status(), r.headers().get("set-cookie").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default())
}

#[tokio::test]
async fn password_opens_the_web_and_nothing_else() {
    let door = |p: &str, secret: &[u8]| app(WebAuth::Password(Password::new(p.into(), secret.to_vec())), Some(TOKEN));
    let a = door("una frase larga", b"secreto");
    let see = |a: Router, c: String| async move { knock(&a, "GET", "/api/overview", &c, false, Value::Null).await.0 };
    for c in ["", "subs=", "subs=a.b.c"] {
        assert_eq!(see(a.clone(), c.into()).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(call(&a, "GET", "/api/overview", Value::Null).await.0, StatusCode::UNAUTHORIZED, "la clave del bot no abre la web");

    let (s, c) = knock(&a, "POST", "/api/session", "", false, json!({"password": "una frase corta"})).await;
    assert_eq!((s, c.as_str()), (StatusCode::UNAUTHORIZED, ""));
    let (s, c) = knock(&a, "POST", "/api/session", "", false, json!({"password": "una frase larga"})).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict") && !c.contains("Secure"), "{c}");
    assert!(knock(&a, "POST", "/api/session", "", true, json!({"password": "una frase larga"})).await.1.ends_with("; Secure"));

    let pass = format!("otra=1; {}", c.split(';').next().unwrap());
    assert_eq!(see(a.clone(), pass.clone()).await, StatusCode::OK);
    // The pass survives a restart, but not another password or another installation.
    assert_eq!(see(door("una frase larga", b"secreto"), pass.clone()).await, StatusCode::OK);
    assert_eq!(see(door("otra frase larga", b"secreto"), pass.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(see(door("una frase larga", b"otro"), pass.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(knock(&a, "GET", "/bot/subscriptions", &pass, false, Value::Null).await.0, StatusCode::UNAUTHORIZED);
    assert!(knock(&a, "DELETE", "/api/session", &pass, false, Value::Null).await.1.starts_with("subs=; Path=/api; Max-Age=0"));

    use jsonwebtoken::{encode, EncodingKey, Header};
    let old = encode(&Header::default(), &json!({"exp": chrono::Utc::now().timestamp() - 600}), &EncodingKey::from_secret(b"secretouna frase larga")).unwrap();
    assert_eq!(see(a.clone(), format!("subs={old}")).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn wrong_passwords_go_one_at_a_time() {
    let a = app(WebAuth::Password(Password::new("una frase larga".into(), vec![1])), None);
    let try_it = || knock(&a, "POST", "/api/session", "", false, json!({"password": "no"}));
    let start = std::time::Instant::now();
    let (x, y, z) = tokio::join!(try_it(), try_it(), try_it());
    assert_eq!([x.0, y.0, z.0], [StatusCode::UNAUTHORIZED, StatusCode::TOO_MANY_REQUESTS, StatusCode::TOO_MANY_REQUESTS]);
    assert!(start.elapsed().as_millis() >= 1000);
}

#[tokio::test]
async fn own_icons_are_small_pictures_only() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let a = open_app();
    let picture = |kind: &str, start: &[u8], size: usize| {
        let mut b = start.to_vec();
        b.resize(size, 7);
        format!("data:{kind};base64,{}", STANDARD.encode(b))
    };
    let webp = b"RIFF\0\0\0\0WEBPVP8 ";
    let good = picture("image/webp", webp, 24 * 1024);
    let with = |icon: &str| {
        let mut v = sub("Coro", 1200, 1, "2026-12-15");
        v["icon"] = json!(icon);
        v
    };
    let id = add(&a, with(&good)).await;
    assert_eq!(overview(&a).await["subscriptions"][0]["icon"], json!(good));
    assert_eq!(call(&a, "GET", "/bot/subscriptions", Value::Null).await.1[0]["icon"], "propio");
    for bad in [
        picture("image/webp", webp, 24 * 1024 + 4), picture("image/webp", b"<svg", 100), picture("image/svg+xml", b"<svg", 100), picture("image/jpeg", webp, 100),
        "data:image/webp;base64,%%%".into(), "data:text/html,hola".into(), "https://ejemplo.com/a.png".into(), "../a".into(),
    ] {
        assert_eq!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), with(&bad)).await.0, StatusCode::BAD_REQUEST, "{}", &bad[..bad.len().min(40)]);
    }
    for ok in [picture("image/jpeg", &[0xFF, 0xD8, 0xFF, 0xE0], 100), "netflix".into(), "1password".into(), String::new()] {
        assert_eq!(call(&a, "PUT", &format!("/api/subscriptions/{id}"), with(&ok)).await.0, StatusCode::NO_CONTENT);
    }
}
