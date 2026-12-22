pub mod auth;
pub mod domain;
pub mod mcp;
pub mod store;

use auth::{check_bot, cookie, WebAuth};
use axum::{
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    middleware::{from_fn_with_state, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, MutexGuard};
use store::{Actor, Answer, ChargeInput, Error, Res, Resolution, SubInput};
use tower_http::{services::{ServeDir, ServeFile}, set_header::SetResponseHeaderLayer};

pub struct App {
    pub db: Mutex<Connection>,
    pub web: WebAuth,
    pub bot_token: Option<String>,
    pub tz: chrono_tz::Tz,
    pub fixed_today: Option<NaiveDate>,
}
impl App {
    pub fn today(&self) -> NaiveDate {
        self.fixed_today.unwrap_or_else(|| Utc::now().with_timezone(&self.tz).date_naive())
    }
    /// Every write runs in a transaction, so a panic leaves no partial data.
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}
type S = State<Arc<App>>;

async fn web_guard(State(a): S, r: Request, next: Next) -> Response {
    match a.web.check(r.headers()).await {
        Ok(()) => next.run(r).await,
        Err(e) => e.into_response(),
    }
}
async fn bot_guard(State(a): S, r: Request, next: Next) -> Response {
    match check_bot(a.bot_token.as_deref(), r.headers()) {
        Ok(()) => next.run(r).await,
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct Enter {
    password: String,
}
async fn enter(State(a): S, h: HeaderMap, Json(e): Json<Enter>) -> Res<Response> {
    let WebAuth::Password(p) = &a.web else { return Err(Error::missing("Aquí no se entra con contraseña.")) };
    Ok(([(header::SET_COOKIE, p.enter(&e.password, &h).await?)], StatusCode::NO_CONTENT).into_response())
}
async fn leave(h: HeaderMap) -> Response {
    ([(header::SET_COOKIE, cookie("", 0, &h))], StatusCode::NO_CONTENT).into_response()
}

async fn overview(State(a): S) -> Res<Json<Value>> {
    let mut o = store::overview(&a.db(), a.today())?;
    o["password"] = json!(matches!(a.web, WebAuth::Password(_)));
    Ok(Json(o))
}
async fn create(State(a): S, Json(i): Json<SubInput>) -> Res<Response> {
    let id = store::create_sub(&mut a.db(), a.today(), &i)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn update(State(a): S, Path(id): Path<i64>, Json(i): Json<SubInput>) -> Res<StatusCode> {
    store::update_sub(&mut a.db(), a.today(), id, &i)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct Remove {
    #[serde(default)]
    with_charges: bool,
}
async fn remove(State(a): S, Path(id): Path<i64>, Query(q): Query<Remove>) -> Res<StatusCode> {
    store::delete_sub(&mut a.db(), a.today(), id, q.with_charges)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct Active {
    active: bool,
}
async fn set_active(State(a): S, Path(id): Path<i64>, Json(b): Json<Active>) -> Res<StatusCode> {
    let t = a.today();
    // Yesterday: a charge expected today no longer counts either.
    store::end_sub(&mut a.db(), t, id, if b.active { None } else { t.pred_opt() })?;
    Ok(StatusCode::NO_CONTENT)
}
async fn answer(State(a): S, Path((id, day)): Path<(i64, NaiveDate)>, Json(b): Json<Answer>) -> Res<StatusCode> {
    store::answer(&mut a.db(), a.today(), Actor::Person, id, day, &b)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn clear_answer(State(a): S, Path((id, day)): Path<(i64, NaiveDate)>) -> Res<StatusCode> {
    store::clear_answer(&mut a.db(), a.today(), id, day)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn resolve(State(a): S, Path(id): Path<i64>, Json(r): Json<Resolution>) -> Res<StatusCode> {
    store::resolve(&mut a.db(), a.today(), id, &r)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct Key {
    key: String,
}
async fn dismiss(State(a): S, Json(k): Json<Key>) -> Res<StatusCode> {
    store::dismiss(&a.db(), &k.key)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn restore_notice(State(a): S, Json(k): Json<Key>) -> Res<StatusCode> {
    store::restore_notice(&a.db(), &k.key)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn bot_subs(State(a): S) -> Res<Json<Value>> {
    Ok(Json(mcp::subscriptions(&a.db(), a.today())?))
}
async fn bot_upcoming(State(a): S) -> Res<Json<Value>> {
    Ok(Json(mcp::upcoming(&a.db(), a.today())?))
}
async fn bot_decisions(State(a): S) -> Res<Json<Value>> {
    Ok(Json(store::decisions(&a.db())?.into()))
}
async fn bot_charge(State(a): S, Json(i): Json<ChargeInput>) -> Res<Json<Value>> {
    Ok(Json(store::record_charge(&mut a.db(), a.today(), &i)?))
}
async fn mcp_post(State(a): S, Json(m): Json<Value>) -> Response {
    match mcp::handle(&mut a.db(), a.today(), &m) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
async fn health(State(a): S) -> Res<&'static str> {
    a.db().query_row("SELECT 1", [], |_| Ok(()))?;
    Ok("ok")
}

pub fn router(app: Arc<App>, web_dir: &str) -> Router {
    let web = Router::new()
        .route("/overview", get(overview))
        .route("/subscriptions", post(create))
        .route("/subscriptions/{id}", put(update).delete(remove))
        .route("/subscriptions/{id}/active", put(set_active))
        .route("/subscriptions/{id}/charges/{day}", put(answer).delete(clear_answer))
        .route("/decisions/{id}", post(resolve))
        .route("/notices/dismiss", post(dismiss).delete(restore_notice))
        .layer(from_fn_with_state(app.clone(), web_guard))
        // The only part of the web app that can be called without a pass.
        .route("/session", post(enter).delete(leave));
    let bot = Router::new()
        .route("/bot/subscriptions", get(bot_subs))
        .route("/bot/upcoming", get(bot_upcoming))
        .route("/bot/decisions", get(bot_decisions))
        .route("/bot/charges", post(bot_charge))
        .route("/mcp", post(mcp_post))
        .layer(from_fn_with_state(app.clone(), bot_guard));
    let files = ServeDir::new(web_dir).fallback(ServeFile::new(format!("{web_dir}/index.html")));
    let h = |n: HeaderName, v: &'static str| SetResponseHeaderLayer::if_not_present(n, HeaderValue::from_static(v));
    Router::new()
        .route("/health", get(health))
        .nest("/api", web.fallback(|| async { Error::missing("Esa ruta no existe.") }))
        .merge(bot)
        .fallback_service(files)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(h(header::CONTENT_SECURITY_POLICY, "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"))
        .layer(h(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(h(header::REFERRER_POLICY, "no-referrer"))
        .layer(h(header::CACHE_CONTROL, "no-cache"))
        .with_state(app)
}
