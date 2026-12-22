//! Servidor MCP mínimo por HTTP, sin sesión: las mismas operaciones que la API del bot.
use crate::store::{self, Actor, Answer, ChargeInput, Error};
use chrono::{Months, NaiveDate};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

fn tools() -> Value {
    let empty = json!({"type": "object", "properties": {}, "additionalProperties": false});
    json!([
        {"name": "listar_suscripciones", "description": "Suscripciones con precio, periodicidad, próximo cobro y texto con el que se reconocen en el banco.", "inputSchema": empty},
        {"name": "proximos_cobros", "description": "Cobros previstos en los próximos 60 días.", "inputSchema": empty},
        {"name": "decisiones_pendientes", "description": "Cobros que esperan una decisión de la persona. El bot no puede resolverlos.", "inputSchema": empty},
        {"name": "cobros_por_confirmar", "description": "Cobros previstos para hoy o los últimos 7 días que la persona aún no ha confirmado. Si está vacío, no hay nada que preguntar.", "inputSchema": empty},
        {"name": "responder_cobro", "description": "Guarda lo que la persona ha contestado a «¿te han cobrado esto?». Úsala solo con su respuesta, nunca por tu cuenta. Es seguro repetirla y una respuesta nueva sustituye a la anterior. No mueve dinero.",
         "inputSchema": {"type": "object", "additionalProperties": false,
            "required": ["subscription_id", "day", "paid"],
            "properties": {
                "subscription_id": {"type": "integer"},
                "day": {"type": "string", "format": "date", "description": "El día del cobro, como lo da cobros_por_confirmar"},
                "paid": {"type": "boolean", "description": "true si se lo han cobrado, false si no"},
                "eur_cents": {"type": "integer", "minimum": 1, "description": "Solo si no fue el importe previsto: el cobro entero en céntimos de euro, sin repartir"}
            }}},
        {"name": "registrar_cobro", "description": "Registra un cobro ya hecho. Es seguro repetirlo con el mismo source y external_id. Si coincide queda confirmado; si no, queda para que decida la persona. No mueve dinero.",
         "inputSchema": {"type": "object", "additionalProperties": false,
            "required": ["source", "external_id", "charged_on", "amount_cents", "currency", "descriptor"],
            "properties": {
                "source": {"type": "string", "description": "Origen: gmail, banco…"},
                "external_id": {"type": "string", "description": "Identificador único y estable en ese origen"},
                "charged_on": {"type": "string", "format": "date"},
                "amount_cents": {"type": "integer", "minimum": 1, "description": "Importe en céntimos de la moneda original"},
                "currency": {"type": "string", "pattern": "^[A-Z]{3}$"},
                "eur_cents": {"type": "integer", "minimum": 1, "description": "Céntimos de euro cobrados. Obligatorio si la moneda no es EUR"},
                "descriptor": {"type": "string", "description": "Texto del cobro tal como aparece"},
                "subscription_id": {"type": "integer", "description": "Solo si es seguro cuál es"}
            }}}
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    subscription_id: i64,
    day: NaiveDate,
    paid: bool,
    eur_cents: Option<i64>,
}

pub fn subscriptions(c: &Connection, today: NaiveDate) -> Result<Value, Error> {
    let mut all = store::overview(c, today)?["subscriptions"].take();
    // Al bot no le sirve una imagen y le ocuparía mucho sitio.
    for s in all.as_array_mut().into_iter().flatten() {
        if s["icon"].as_str().is_some_and(|i| i.starts_with("data:")) {
            s["icon"] = json!("propio");
        }
    }
    Ok(all)
}
pub fn upcoming(c: &Connection, today: NaiveDate) -> Result<Value, Error> {
    let e = store::events(c, today, today, today + Months::new(2))?;
    Ok(json!(e.into_iter().filter(|e| e.status == "expected").collect::<Vec<_>>()))
}

/// `None` para las notificaciones, que no llevan respuesta.
pub fn handle(c: &mut Connection, today: NaiveDate, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let result = match msg["method"].as_str().unwrap_or("") {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = if ["2025-03-26", "2025-06-18"].contains(&asked) { asked } else { "2025-06-18" };
            json!({"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": {"name": "subs", "version": env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
            let out = match msg["params"]["name"].as_str().unwrap_or("") {
                "listar_suscripciones" => subscriptions(c, today),
                "proximos_cobros" => upcoming(c, today),
                "decisiones_pendientes" => store::decisions(c).map(Value::from),
                "cobros_por_confirmar" => store::unanswered(c, today),
                "responder_cobro" => serde_json::from_value::<Reply>(args)
                    .map_err(|e| Error::bad(format!("Datos no válidos: {e}")))
                    .and_then(|r| store::answer(c, today, Actor::Bot, r.subscription_id, r.day, &Answer { paid: r.paid, eur_cents: r.eur_cents }))
                    .map(|_| json!({"saved": true})),
                "registrar_cobro" => serde_json::from_value::<ChargeInput>(args)
                    .map_err(|e| Error::bad(format!("Datos no válidos: {e}")))
                    .and_then(|i| store::record_charge(c, today, &i)),
                _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "Herramienta desconocida"}})),
            };
            let (text, failed) = match out {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e.1, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Método desconocido"}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
