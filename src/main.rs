use subs::{auth::{Access, Password, WebAuth}, router, store, App};
use std::{env, fs, path::Path, sync::{Arc, Mutex}, time::Duration};

type Any = Box<dyn std::error::Error>;
const COPIES: usize = 14;

/// Una copia al día, coherente aunque haya escrituras, y se guardan las 14 últimas.
fn backup(app: &App, dir: &Path) -> Result<(), Any> {
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("subs-{}.db", app.today()));
    if !target.exists() {
        let tmp = dir.join("en-curso.tmp");
        let _ = fs::remove_file(&tmp);
        app.db().execute("VACUUM INTO ?", [tmp.to_str().ok_or("ruta no válida")?])?;
        fs::rename(&tmp, &target)?;
    }
    let mut all: Vec<_> = fs::read_dir(dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("subs-") && n.ends_with(".db")))
        .collect();
    all.sort();
    for old in all.iter().rev().skip(COPIES) {
        fs::remove_file(old)?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Any> {
    let var = |k: &str| env::var(k).ok().filter(|v| !v.is_empty());
    let dev = var("SUBS_DEV").as_deref() == Some("1");
    // Cada clave se da directamente o en un archivo: NOMBRE o NOMBRE_FILE.
    let secret = |k: &str| match var(&format!("{k}_FILE")) {
        Some(f) => fs::read_to_string(f).map(|s| Some(s.trim().to_string())),
        None => Ok(var(k)),
    };
    let dir = var("SUBS_DATA").unwrap_or("/data".into());
    let db = store::open(&format!("{dir}/subs.db"))?;
    let web = match (var("ACCESS_TEAM_DOMAIN"), var("ACCESS_AUD"), secret("SUBS_PASSWORD")?) {
        (Some(d), Some(a), None) => WebAuth::Access(Access::new(&d, a)),
        (None, None, Some(p)) if p.chars().count() < Password::MIN => return Err(format!("SUBS_PASSWORD necesita al menos {} caracteres.", Password::MIN).into()),
        (None, None, Some(p)) => WebAuth::Password(Password::new(p, store::session_key(&db)?)),
        (None, None, None) if dev => WebAuth::Open,
        (None, None, None) => return Err("Falta SUBS_PASSWORD. Sin ella no arranco: la web quedaría abierta.".into()),
        (Some(_), Some(_), Some(_)) => return Err("Elige una forma de entrar: SUBS_PASSWORD o Cloudflare Access, no las dos.".into()),
        _ => return Err("Cloudflare Access necesita ACCESS_TEAM_DOMAIN y ACCESS_AUD.".into()),
    };
    let bot_token = secret("SUBS_BOT_TOKEN")?;
    if bot_token.as_ref().is_some_and(|t| t.len() < 32) {
        return Err("La clave del bot necesita al menos 32 caracteres.".into());
    }
    let zone = var("TZ").unwrap_or("Europe/Madrid".into());
    let tz = zone.parse().map_err(|_| format!("No conozco la zona horaria {zone}. Se escribe como Europe/Madrid."))?;
    let fixed_today = if dev { var("SUBS_TODAY").map(|d| d.parse()).transpose()? } else { None };
    let app = Arc::new(App { db: Mutex::new(db), web, bot_token, tz, fixed_today });

    let copier = app.clone();
    tokio::spawn(async move {
        let dir = Path::new(&dir).join("copias");
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = backup(&copier, &dir) {
                eprintln!("La copia diaria ha fallado: {e}");
            }
        }
    });

    let addr = var("SUBS_ADDR").unwrap_or("0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("Subs escucha en {addr}");
    axum::serve(listener, router(app, &var("SUBS_WEB").unwrap_or("/app/web".into())))
        .with_graceful_shutdown(async {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        })
        .await?;
    Ok(())
}
