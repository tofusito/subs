//! Who gets in: the person, with a password or through Cloudflare Access; the bot with its token, only to its own routes.
use crate::store::{Error, Res};
use axum::http::{header::COOKIE, HeaderMap, StatusCode};
use jsonwebtoken::{decode, decode_header, encode, jwk::JwkSet, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde_json::json;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

pub enum WebAuth {
    /// Only for local testing.
    Open,
    Access(Access),
    Password(Password),
}
pub struct Access {
    issuer: String,
    audience: String,
    keys: Mutex<Option<(Instant, JwkSet)>>,
    http: reqwest::Client,
}
impl Access {
    pub fn new(team_domain: &str, audience: String) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(5)).build().expect("cliente HTTP");
        Access { issuer: format!("https://{team_domain}"), audience, keys: Mutex::new(None), http }
    }
    #[doc(hidden)]
    pub fn with_keys(team_domain: &str, audience: String, keys: JwkSet) -> Self {
        Access { keys: Mutex::new(Some((Instant::now(), keys))), ..Self::new(team_domain, audience) }
    }
    async fn key(&self, kid: &str) -> Option<DecodingKey> {
        let mut slot = self.keys.lock().await;
        let find = |s: &JwkSet| s.find(kid).and_then(|k| DecodingKey::from_jwk(k).ok());
        if let Some((at, set)) = &*slot {
            let age = at.elapsed();
            let hit = find(set);
            // Cloudflare rotates its keys: refresh them every hour, or sooner when an unknown one arrives.
            if (hit.is_some() && age < Duration::from_secs(3600)) || age < Duration::from_secs(30) {
                return hit;
            }
        }
        let url = format!("{}/cdn-cgi/access/certs", self.issuer);
        let set: JwkSet = self.http.get(url).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        let hit = find(&set);
        *slot = Some((Instant::now(), set));
        hit
    }
    async fn valid(&self, token: &str) -> bool {
        let Ok(head) = decode_header(token) else { return false };
        let Some(kid) = head.kid else { return false };
        let Some(key) = self.key(&kid).await else { return false };
        let mut v = Validation::new(Algorithm::RS256);
        v.set_audience(&[&self.audience]);
        v.set_issuer(&[&self.issuer]);
        v.set_required_spec_claims(&["exp", "aud", "iss"]);
        decode::<serde_json::Value>(token, &key, &v).is_ok()
    }
}
const DAYS: i64 = 90;
/// A single password. The pass is signed with the installation's secret and the password itself, so changing it expires them all.
pub struct Password {
    password: String,
    key: Vec<u8>,
    turn: Mutex<()>,
}
impl Password {
    pub const MIN: usize = 12;
    pub fn new(password: String, mut secret: Vec<u8>) -> Self {
        secret.extend_from_slice(password.as_bytes());
        Password { password, key: secret, turn: Mutex::new(()) }
    }
    fn valid(&self, h: &HeaderMap) -> bool {
        let cookies = h.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
        let mut v = Validation::new(Algorithm::HS256);
        v.set_required_spec_claims(&["exp"]);
        cookies.filter_map(|c| c.trim().strip_prefix("subs=")).any(|t| decode::<serde_json::Value>(t, &DecodingKey::from_secret(&self.key), &v).is_ok())
    }
    /// Attempts go one at a time and each failure costs a second, so guessing is slow.
    pub async fn enter(&self, given: &str, h: &HeaderMap) -> Res<String> {
        let _turn = self.turn.try_lock().map_err(|_| Error(StatusCode::TOO_MANY_REQUESTS, "Espera un momento y prueba otra vez.".into()))?;
        if !bool::from(self.password.as_bytes().ct_eq(given.as_bytes())) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            return Err(Error(StatusCode::UNAUTHORIZED, "Esa no es la contraseña.".into()));
        }
        let exp = chrono::Utc::now().timestamp() + DAYS * 86_400;
        let pass = encode(&Header::default(), &json!({ "exp": exp }), &EncodingKey::from_secret(&self.key))
            .map_err(|_| Error(StatusCode::INTERNAL_SERVER_ERROR, "No se ha podido entrar. Inténtalo otra vez.".into()))?;
        Ok(cookie(&pass, DAYS * 86_400, h))
    }
}
/// `Secure` only behind HTTPS: on a home network without it, the browser would reject the pass.
pub fn cookie(pass: &str, seconds: i64, h: &HeaderMap) -> String {
    let https = h.get("x-forwarded-proto").is_some_and(|v| v.as_bytes().starts_with(b"https"));
    format!("subs={pass}; Path=/api; Max-Age={seconds}; HttpOnly; SameSite=Strict{}", if https { "; Secure" } else { "" })
}
impl WebAuth {
    pub async fn check(&self, h: &HeaderMap) -> Res<()> {
        let ok = match self {
            WebAuth::Open => true,
            WebAuth::Access(a) => match h.get("cf-access-jwt-assertion").and_then(|v| v.to_str().ok()) {
                Some(t) => a.valid(t).await,
                None => false,
            },
            // 401 and not 403: the web app shows the sign-in screen.
            WebAuth::Password(p) => return if p.valid(h) { Ok(()) } else { Err(Error(StatusCode::UNAUTHORIZED, "Entra con tu contraseña.".into())) },
        };
        if ok { Ok(()) } else { Err(Error(StatusCode::FORBIDDEN, "Tu sesión ha caducado. Recarga la página.".into())) }
    }
}

pub fn check_bot(expected: Option<&str>, h: &HeaderMap) -> Res<()> {
    let given = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    match (expected, given) {
        (Some(e), Some(g)) if bool::from(e.as_bytes().ct_eq(g.as_bytes())) => Ok(()),
        _ => Err(Error(StatusCode::UNAUTHORIZED, "Clave del bot no válida.".into())),
    }
}
