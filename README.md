# NetPulse for MikroTik

NetPulse is a lightweight, self-hosted web application for monitoring internet traffic on MikroTik routers. Built with Rust, it collects WAN interface statistics through the RouterOS REST API and stores historical data locally in SQLite.

NetPulse provides a clear overview of your internet connection, helping you track bandwidth usage, identify traffic peaks, and monitor daily data consumption.

## Features

- **Live monitoring** — track current download and upload speeds.
- **Interactive charts** — explore hourly, daily, weekly, monthly, or custom time ranges.
- **Daily traffic statistics** — view downloaded, uploaded, and total data usage for each day.
- **CSV export** — download traffic statistics for further analysis.
- **Persistent storage** — keep historical measurements locally in SQLite.
- **Responsive interface** — desktop and mobile support with dark and light themes.
- **Multilingual support** — English and Russian.
- **Docker deployment** — run the entire application in a single container.

NetPulse requires only read access to the RouterOS REST API. It runs independently of your browser and does not modify your router configuration.

## Installation

Use Docker on Linux (AMD64 or ARM64) and a MikroTik router with HTTPS REST access. The monitoring account needs the [RouterOS policies](https://manual.mikrotik.com/docs/developer-guides/rest-api/#create-a-rest-user) `read`, `api` and `rest-api`.

### Configure NetPulse

For a self-signed certificate, replace the host and port below with your router's HTTPS endpoint. Run this in Bash to print the SHA-256 fingerprint without sending credentials.

```bash
host=192.168.88.1
port=443
openssl s_client -connect "$host:$port" -servername "$host" </dev/null 2>/dev/null |
  openssl x509 -noout -fingerprint -sha256 |
  sed 's/.*=/CERT_SHA256=/'
```

Verify the fingerprint against a trusted copy of the router certificate before using it. Save these settings in a local `.env` file with permissions `600` or enter them directly in [Portainer](#run-from-ghcr-with-portainer). Replace the example values and paste the verified fingerprint after `CERT_SHA256=`. Leave it empty for a publicly trusted certificate matching the router hostname.

```dotenv
ROUTER_URL=https://192.168.88.1
ROUTER_USER=monitoring
ROUTER_PASSWORD=replace-me
CERT_SHA256=
WAN=ether1
TIME_ZONE=Europe/Amsterdam
POLL_SECONDS=10
FLUSH_SECONDS=300
```

NetPulse polls every 10 seconds and saves the buffered readings in one SQLite transaction every 5 minutes by default. Charts, daily totals and CSV exports include the latest readings immediately. Adjust `POLL_SECONDS` and `FLUSH_SECONDS` independently. A normal stop flushes pending readings. A power loss or forced stop can lose readings since the last successful write.

If SQLite cannot save a batch, NetPulse retries at the next flush. The buffer holds up to 10,000 readings (about 28 hours at the default polling rate). Once full, it skips new readings until the pending batch is saved, then releases the extra memory.

### Run from GHCR with Docker Compose

Save this as `compose.yaml` next to `.env` in a new directory. Docker pulls the prebuilt image for your CPU. No Git clone, Rust toolchain or local build is required.

```yaml
services:
  netpulse:
    image: ghcr.io/bogdannl/mikrotik-netpulse:latest
    restart: unless-stopped
    env_file: .env
    environment:
      LISTEN: 0.0.0.0:8080
      DB_PATH: /data/stats.sqlite
    ports:
      - "127.0.0.1:${PORT:-8080}:8080"
    volumes:
      - stats:/data

volumes:
  stats:
```

Run these commands in that directory to install or update NetPulse. The `stats` volume keeps your history across updates. To pin a release, replace `:latest` with `:v0.1.2`.

```bash
docker compose pull
docker compose up -d
```

Open [http://127.0.0.1:8080](http://127.0.0.1:8080). Speed readings appear after two polls.

### Run from GHCR with Portainer

1. In your Docker Standalone environment, open **Stacks → Add stack**, name it `netpulse` and select [Web editor](https://docs.portainer.io/user/docker/stacks/add). To fix an existing stack, open its **Editor** and keep the same volume mapping to preserve your history.
2. Paste the YAML below. It passes stack variables directly to the container. No `env_file` entry is needed.

```yaml
services:
  netpulse:
    image: ghcr.io/bogdannl/mikrotik-netpulse:latest
    restart: unless-stopped
    environment:
      ROUTER_URL: "${ROUTER_URL:?Set ROUTER_URL}"
      ROUTER_USER: "${ROUTER_USER:?Set ROUTER_USER}"
      ROUTER_PASSWORD: "${ROUTER_PASSWORD:?Set ROUTER_PASSWORD}"
      CERT_SHA256: "${CERT_SHA256:-}"
      WAN: "${WAN:?Set WAN}"
      TIME_ZONE: "${TIME_ZONE:?Set TIME_ZONE}"
      POLL_SECONDS: "${POLL_SECONDS:-10}"
      FLUSH_SECONDS: "${FLUSH_SECONDS:-300}"
      LISTEN: "0.0.0.0:8080"
      DB_PATH: /data/stats.sqlite
    ports:
      - "${PUBLISH_IP:-127.0.0.1}:${PORT:-8080}:8080"
    volumes:
      - stats:/data

volumes:
  stats:
```

3. Under **Environment variables**, enter `ROUTER_URL`, `ROUTER_USER`, `ROUTER_PASSWORD`, `WAN` and `TIME_ZONE`, or select **Load variables from .env file**. For a self-signed certificate, also set `CERT_SHA256` to the [verified fingerprint](#configure-netpulse).
4. Select **Deploy the stack** or **Update the stack**. If a required value is missing or empty, Compose names it in the error. Correct the value and redeploy.

By default, the dashboard is available at [http://127.0.0.1:8080](http://127.0.0.1:8080) on the Docker host. For access from another device on a trusted LAN, set `PUBLISH_IP` to the Docker host's LAN address and open that address on port `8080`. The dashboard has no login. Keep it off the public internet.

### Run from GHCR with Docker CLI

To skip Compose, run the following command from the directory containing `.env`. Docker CLI reads values literally, so omit quotes around the password.

```bash
docker run -d --name netpulse --restart unless-stopped \
  --env-file .env -e LISTEN=0.0.0.0:8080 -e DB_PATH=/data/stats.sqlite \
  -p 127.0.0.1:8080:8080 -v netpulse-data:/data \
  ghcr.io/bogdannl/mikrotik-netpulse:v0.1.2
```

### Build from source

Place `.env` in the cloned repository and run `docker compose up -d --build` with the repository's original `compose.yaml`.

## Screenshot

![NetPulse Dashboard](./docs/dashboard.png)
