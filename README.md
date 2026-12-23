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

Verify the fingerprint against a trusted copy of the router certificate before using it. Create a local `.env` file with permissions `600`. Replace the example values and paste the verified fingerprint after `CERT_SHA256=`. Leave it empty for a publicly trusted certificate matching the router hostname.

```dotenv
ROUTER_URL=https://192.168.88.1
ROUTER_USER=monitoring
ROUTER_PASSWORD=replace-me
CERT_SHA256=
WAN=ether1
TIME_ZONE=Europe/Amsterdam
```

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

Run these commands in that directory to install or update NetPulse. The `stats` volume keeps your history across updates. To pin a release, replace `:latest` with `:v0.1.0`.

```bash
docker compose pull
docker compose up -d
```

Open [http://127.0.0.1:8080](http://127.0.0.1:8080). Speed readings appear after two polls.

### Run from GHCR with Docker CLI

To skip Compose, run the following command from the directory containing `.env`. Docker CLI reads values literally, so omit quotes around the password.

```bash
docker run -d --name netpulse --restart unless-stopped \
  --env-file .env -e LISTEN=0.0.0.0:8080 -e DB_PATH=/data/stats.sqlite \
  -p 127.0.0.1:8080:8080 -v netpulse-data:/data \
  ghcr.io/bogdannl/mikrotik-netpulse:v0.1.0
```

### Build from source

Place `.env` in the cloned repository and run `docker compose up -d --build` with the repository's original `compose.yaml`.

## Screenshot

![NetPulse Dashboard](./docs/dashboard.png)
