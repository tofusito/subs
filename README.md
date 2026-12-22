# Subs

All your subscriptions in one place: what they cost per month and per year, which day they are charged and how much you have paid so far. You install it on your own server and the data stays there.

![Subs in action: treemap, calendar, spending and custom icons](docs/subs.gif)

- **Treemap (Mosaico):** this month's or this year's spending, with each subscription drawn to size.
- **Calendar (Almanaque):** which day each one is charged.
- **Spent (Gastado):** what you have actually paid, by sector and by subscription.
- **Your icons:** more than 70 included, and you can upload any image. It is cropped, centered and compressed for you.
- **Shared costs, free trials and yearly payments:** each one counts as it should.

The interface is in Spanish and totals are in euros. Charges in other currencies are saved with their amount in euros.

The video uses made-up data.

## Install

You need Docker with Compose.

1. Download the project:

   ```sh
   git clone https://github.com/tofusito/subs.git && cd subs
   ```

2. Create your configuration and set a password of 12 characters or more in `.env`:

   ```sh
   cp .env.example .env
   ```

3. Start it:

   ```sh
   docker compose up -d
   ```

Open `http://<your-server>:8080`. It starts empty.

If there is no image for your machine, Docker builds it there. That takes a few minutes and runs the tests.

## Use it away from home

Over HTTP, the password travels unencrypted. Outside your network, put Subs behind an HTTPS proxy (Caddy, Traefik, Nginx or a tunnel) that sends `X-Forwarded-Proto: https`.

Cloudflare Access can replace the password: in `compose.yaml`, swap `SUBS_PASSWORD` for `ACCESS_TEAM_DOMAIN` (`your-team.cloudflareaccess.com`) and `ACCESS_AUD`.

## Update

```sh
git pull && docker compose pull && docker compose up -d
```

If you build the image yourself, use `docker compose up -d --build`.

## Backups

A backup is saved every day in `/data/copias`, inside the volume, and the last 14 are kept. To copy them to the current folder:

```sh
docker compose cp subs:/data/copias .
```

`docker compose down -v` deletes the volume and all your data.

## Configuration

| Variable | What it does |
|---|---|
| `SUBS_PASSWORD` | Password to sign in. Changing it closes every session. |
| `TZ` | Time zone. Defaults to `Europe/Madrid`. |
| `PORT` | Port on your server. Defaults to `8080`. |
| `SUBS_BOT_TOKEN` | Token for the bot, 32 characters or more. Without it, the bot cannot sign in. |

`SUBS_PASSWORD_FILE` and `SUBS_BOT_TOKEN_FILE` read the value from a file, such as a Docker secret.

## Connect a bot

With `SUBS_BOT_TOKEN` set, any assistant that supports MCP can use `http://<your-server>:8080/mcp` with the header `Authorization: Bearer <token>`. It can:

- see your subscriptions and upcoming charges;
- ask you whether something was charged and save your answer;
- record a charge it has seen in your bank or email.

If a charge does not match, it is left for you to decide. The bot cannot edit or delete anything, and it never moves money.

## Development

Rust (Axum, SQLite) and React. `docker build -t subs .` compiles it and runs the tests.

To try it with made-up data:

```sh
docker run --rm -p 127.0.0.1:8080:8080 -e SUBS_DEV=1 -e SUBS_TODAY=2026-12-22 -e SUBS_BOT_TOKEN=test-token-with-more-than-32-letters subs
python3 tests/demo.py http://127.0.0.1:8080
```

`SUBS_DEV=1` opens the web app without a password. Do not use it with your own data.

## License

[MIT](LICENSE). The Gabarito and Instrument Sans fonts are under the OFL license (in `web/public/fonts`). Logos come from [Simple Icons](https://simpleicons.org) and are trademarks of their owners.
