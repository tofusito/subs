CREATE TABLE IF NOT EXISTS sectors(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL, ink TEXT NOT NULL, position INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS subscriptions(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, icon TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL, ink TEXT NOT NULL, sector_id TEXT NOT NULL REFERENCES sectors(id),
  every_months INTEGER NOT NULL CHECK(every_months BETWEEN 1 AND 60),
  anchor TEXT NOT NULL, ended_on TEXT, account TEXT NOT NULL DEFAULT '',
  share_bp INTEGER NOT NULL DEFAULT 10000 CHECK(share_bp BETWEEN 1 AND 10000),
  match_text TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', estimated INTEGER NOT NULL DEFAULT 0,
  cancel_requested INTEGER NOT NULL DEFAULT 0, trial INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE IF NOT EXISTS prices(
  subscription_id INTEGER NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
  valid_from TEXT NOT NULL, amount_cents INTEGER NOT NULL CHECK(amount_cents >= 0),
  currency TEXT NOT NULL, eur_cents INTEGER NOT NULL CHECK(eur_cents >= 0),
  PRIMARY KEY(subscription_id, valid_from)
) STRICT;
CREATE TABLE IF NOT EXISTS charges(
  id INTEGER PRIMARY KEY, subscription_id INTEGER REFERENCES subscriptions(id),
  due_on TEXT, charged_on TEXT NOT NULL, amount_cents INTEGER NOT NULL, currency TEXT NOT NULL,
  eur_cents INTEGER NOT NULL, descriptor TEXT NOT NULL, source TEXT NOT NULL, external_id TEXT NOT NULL,
  request TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('confirmed','review','ignored')),
  UNIQUE(source, external_id)
) STRICT;
CREATE UNIQUE INDEX IF NOT EXISTS one_charge_per_due ON charges(subscription_id, due_on)
  WHERE due_on IS NOT NULL AND status <> 'ignored';
CREATE TABLE IF NOT EXISTS decisions(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN('price_change','unknown','unexpected')),
  charge_id INTEGER NOT NULL UNIQUE REFERENCES charges(id), previous_cents INTEGER,
  resolution TEXT, created_on TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS activity(
  id INTEGER PRIMARY KEY, day TEXT NOT NULL, actor TEXT NOT NULL, text TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS dismissed(key TEXT PRIMARY KEY) STRICT;
-- Cobros previstos que al final no se cobraron: ni suman ni se vuelve a preguntar por ellos.
CREATE TABLE IF NOT EXISTS skipped(
  subscription_id INTEGER NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE, due_on TEXT NOT NULL,
  PRIMARY KEY(subscription_id, due_on)
) STRICT;
-- Firma los pases de la entrada con contraseña. Cada instalación crea el suyo.
CREATE TABLE IF NOT EXISTS session_key(id INTEGER PRIMARY KEY CHECK(id=1), secret BLOB NOT NULL) STRICT;
INSERT OR IGNORE INTO session_key VALUES(1, randomblob(32));
INSERT OR IGNORE INTO sectors VALUES
 ('casa','Casa','#FFC42E','#2D2000',1),('ocio','Ocio','#E8432E','#FFFFFF',2),
 ('ia','IA','#6B46E5','#FFFFFF',3),('nube','Nube','#8ED1F7','#10263A',4),
 ('salud','Salud','#12805C','#FFFFFF',5),('trabajo','Trabajo','#24406E','#FFFFFF',6),
 ('transporte','Transporte','#F39A6B','#331505',7),('movil','Móvil','#E27AB0','#3A0A24',8),('otros','Otros','#AEB9C6','#16233B',9);
