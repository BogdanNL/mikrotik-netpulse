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

## Screenshot

![NetPulse Dashboard](./docs/dashboard.png)
