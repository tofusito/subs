# Subs

Tus suscripciones en un solo sitio: cuánto te cuestan al mes y al año, qué día se cobran y cuánto llevas pagado. Lo instalas en tu servidor y los datos se quedan ahí.

![Mosaico](docs/mosaico.png)

- **Mosaico:** el gasto del mes o del año, con cada suscripción a su tamaño.
- **Almanaque:** qué día se cobra cada una.
- **Gastado:** lo que has pagado de verdad, por sector y por suscripción.
- **Tus iconos:** más de 70 incluidos, y puedes subir cualquier imagen. Se recorta, se centra y se comprime sola.
- **Gastos a medias, pruebas gratis y pagos anuales:** cuentan como toca.

Está en español y suma en euros. Los cobros en otra moneda se guardan con su importe en euros.

<p><img src="docs/almanaque.png" width="32%" alt="Almanaque"> <img src="docs/gastado.png" width="32%" alt="Gastado"> <img src="docs/icono.png" width="32%" alt="Subir un icono"></p>

Las capturas usan datos inventados.

## Instalar

Necesitas Docker con Compose.

1. Descarga el proyecto:

   ```sh
   git clone https://github.com/tofusito/subs.git && cd subs
   ```

2. Crea tu configuración y escribe una contraseña de 12 caracteres o más en `.env`:

   ```sh
   cp .env.example .env
   ```

3. Arranca:

   ```sh
   docker compose up -d
   ```

Ábrelo en `http://<tu-servidor>:8080`. Empieza vacío.

Si no hay imagen para tu equipo, Docker la construye ahí mismo. Tarda unos minutos y ejecuta las pruebas.

## Abrirlo fuera de casa

La contraseña viaja sin cifrar por HTTP. Fuera de tu red, ponlo detrás de un proxy con HTTPS (Caddy, Traefik, Nginx o un túnel) que envíe `X-Forwarded-Proto: https`.

Si usas Cloudflare Access, puede sustituir a la contraseña: en `compose.yaml`, cambia `SUBS_PASSWORD` por `ACCESS_TEAM_DOMAIN` (`tu-equipo.cloudflareaccess.com`) y `ACCESS_AUD`.

## Actualizar

```sh
git pull && docker compose pull && docker compose up -d
```

Si construyes la imagen tú, usa `docker compose up -d --build`.

## Copias de seguridad

Cada día se guarda una copia en `/data/copias`, dentro del volumen, y se conservan 14. Para sacarlas a la carpeta actual:

```sh
docker compose cp subs:/data/copias .
```

`docker compose down -v` borra el volumen con todos los datos.

## Configuración

| Variable | Para qué |
|---|---|
| `SUBS_PASSWORD` | Contraseña para entrar. Al cambiarla se cierran todas las sesiones. |
| `TZ` | Zona horaria. Por defecto, `Europe/Madrid`. |
| `PORT` | Puerto en tu servidor. Por defecto, `8080`. |
| `SUBS_BOT_TOKEN` | Clave del bot, de 32 caracteres o más. Sin ella el bot no entra. |

`SUBS_PASSWORD_FILE` y `SUBS_BOT_TOKEN_FILE` leen el valor de un archivo, por ejemplo un secreto de Docker.

## Conectar un bot

Con `SUBS_BOT_TOKEN`, un asistente compatible con MCP puede usar `http://<tu-servidor>:8080/mcp` con la cabecera `Authorization: Bearer <clave>`. Puede:

- ver las suscripciones y los próximos cobros;
- preguntarte si te han cobrado algo y guardar tu respuesta;
- registrar un cobro que ha visto en el banco o en el correo.

Si un cobro no cuadra, lo deja para que decidas tú. El bot no puede editar ni borrar, y nunca mueve dinero.

## Desarrollo

Rust (Axum, SQLite) y React. `docker build -t subs .` compila y ejecuta las pruebas.

Para verlo con datos inventados:

```sh
docker run --rm -p 127.0.0.1:8080:8080 -e SUBS_DEV=1 -e SUBS_TODAY=2026-12-22 -e SUBS_BOT_TOKEN=clave-de-prueba-con-mas-de-32-letras subs
python3 tests/demo.py http://127.0.0.1:8080
```

`SUBS_DEV=1` abre la web sin contraseña. No lo uses con tus datos.

## Licencia

[MIT](LICENSE). Las fuentes Gabarito e Instrument Sans llevan la licencia OFL (en `web/public/fonts`). Los logotipos vienen de [Simple Icons](https://simpleicons.org) y son marcas de sus dueños.
