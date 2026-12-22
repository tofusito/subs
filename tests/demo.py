#!/usr/bin/env python3
"""Loads made-up data into a test copy (SUBS_DEV=1): demo.py http://subs-dev:8080"""
import json, sys, urllib.request as u
B = sys.argv[1]
K = {"authorization": "Bearer test-token-with-more-than-32-letters", "content-type": "application/json"}
def post(p, d):
    r = u.urlopen(u.Request(B + p, json.dumps(d).encode(), K)); t = r.read(); return json.loads(t) if t else None
I = json.load(open(__file__.rsplit("/", 2)[0] + "/web/src/icons.json"))
def sub(name, icon, sector, cents, every, anchor, **k):
    c = I.get(icon, {}).get("color", "#24406E")
    ink = "#06122B" if sum(int(c[i:i+2], 16) * w for i, w in ((1, .3), (3, .59), (5, .11))) > 140 else "#FFFFFF"
    return post("/api/subscriptions", dict(name=name, icon=icon, color=c, ink=ink, sector_id=sector, every_months=every, anchor=anchor, amount_cents=cents, currency="EUR", match_text=name) | k)
sub("Netflix", "netflix", "ocio", 1299, 1, "2025-11-08")
sub("Strava", "strava", "salud", 2999, 6, "2026-12-27")
sub("ChatGPT", "openai", "ia", 2300, 1, "2026-01-24", estimated=True, note="Falta confirmar el día")
sub("Dominio", "namecheap", "trabajo", 1200, 12, "2027-01-03")
sub("Dropbox", "dropbox", "nube", 0, 1, "2026-12-15", estimated=True)
sub("Seguro del coche", "coche", "transporte", 1890, 1, "2026-02-02")
sub("Gimnasio", "gym", "salud", 3490, 1, "2026-01-05")
sub("Spotify", "spotify", "ocio", 2099, 1, "2026-12-24", share_bp=5000)
sub("iCloud", "icloud", "nube", 11999, 12, "2026-12-29", share_bp=3333)
sub("Agua", "agua", "casa", 2501, 1, "2026-12-21", share_bp=5000)
def charge(i, t, c, d): print(post("/bot/charges", dict(source="banco", external_id=i, charged_on=d, amount_cents=c, currency="EUR", descriptor=t)))
charge("a", "GIMNASIO", 3490, "2026-12-05")
charge("b", "NETFLIX", 1399, "2026-12-08")
charge("c", "PADDLE NOTEAPP", 600, "2026-12-19")
sub("Canva", "canva", "trabajo", 0, 1, "2027-01-15", trial=True, share_bp=5000)
# Charges confirmed by hand: a full year and part of the previous one for the Gastado view
ids = {s["name"]: s["id"] for s in json.load(u.urlopen(u.Request(B + "/bot/subscriptions", headers=K)))}
def paid(name, day, cents=None):
    b = {"paid": True} | ({"eur_cents": cents} if cents else {})
    u.urlopen(u.Request(f"{B}/api/subscriptions/{ids[name]}/charges/{day}", json.dumps(b).encode(), K, method="PUT"))
for m in range(1, 12):
    paid("Gimnasio", f"2026-{m:02}-05")
    paid("Netflix", f"2026-{m:02}-08", 1199 if m < 6 else None)
    if m > 1: paid("Seguro del coche", f"2026-{m:02}-02")
    if m < 10: paid("ChatGPT", f"2026-{m:02}-24")
for m in range(1, 13):
    paid("Netflix", f"2025-{m:02}-08", 1199)
    if m > 3: paid("Gimnasio", f"2025-{m:02}-05", 2990)
paid("Dominio", "2026-01-03"); paid("Strava", "2025-12-27"); paid("Strava", "2026-06-27")
