<div align="center">

# ⚰️ REAPER-API

### The Rust engine behind the SHINIGAMI feed

*A single-author microblog API — axum + SQLx + PostgreSQL, built for speed, safety, and one voice.*

<br/>

[![Stars](https://img.shields.io/github/stars/codennomad/Reaper-api?style=for-the-badge&color=b91c1c)](https://github.com/codennomad/Reaper-api/stargazers)
[![Forks](https://img.shields.io/github/forks/codennomad/Reaper-api?style=for-the-badge&color=b91c1c)](https://github.com/codennomad/Reaper-api/network/members)
[![License](https://img.shields.io/github/license/codennomad/Reaper-api?style=for-the-badge&color=b91c1c)](./LICENSE)
[![Last Commit](https://img.shields.io/github/last-commit/codennomad/Reaper-api?style=for-the-badge&color=b91c1c)](https://github.com/codennomad/Reaper-api/commits)
[![Top Language](https://img.shields.io/github/languages/top/codennomad/Reaper-api?style=for-the-badge&color=b91c1c)](https://github.com/codennomad/Reaper-api)

<br/>

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![axum](https://img.shields.io/badge/axum-0.8-8B0000?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/tokio-rs/axum)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-4169E1?style=for-the-badge&logo=postgresql&logoColor=white)](https://www.postgresql.org)
[![Docker](https://img.shields.io/badge/Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white)](https://www.docker.com)

<br/>

Frontend: **[codennomad/Reaper](https://github.com/codennomad/Reaper)** (React 19 · PWA) — live at [reaper.codennomad.com](https://reaper.codennomad.com)

</div>

---

## 💀 What & why

**Reaper-api** is the backend for [Reaper](https://github.com/codennomad/Reaper), a single-author microblog. It serves the public timeline, threads, hashtags, and anonymous engagement counters to anyone — and gates every write behind a single admin identity authenticated by PIN.

It's written in **Rust** for the qualities that matter in a small self-hosted service you leave running: a tiny memory footprint, no garbage-collection pauses, a statically-typed data layer via SQLx, and a single stripped release binary that boots, runs its own migrations, and starts serving. The whole thing ships as one Docker container next to a Postgres container.

## ✨ Features

- **📡 Public read API** — timeline (pinned-first, newest-next), single posts, full threads with ancestor chains, and per-hashtag feeds.
- **🔐 Single-author auth** — one admin PIN, compared in constant time, exchanged for a signed **JWT**; all writes require a valid `Bearer` token.
- **🖼️ Media uploads with EXIF stripping** — uploaded images are decoded and **re-encoded server-side**, dropping all metadata (EXIF geolocation included). GIFs pass through untouched to preserve animation; WebP is normalized to PNG.
- **❤️ Anonymous engagement** — like / repost / view counters increment without accounts (the frontend dedups per-browser).
- **#️⃣ Hashtag extraction** — post bodies are parsed for `#tags`, which are stored and indexed for tag pages.
- **🛡️ Rate limiting** — per-IP governors via `tower_governor`: a global ceiling (~5 req/s sustained, burst 50) plus a strict anti-brute-force limiter on `/auth/login` (burst 5, then ~6/min), both IP-aware behind a reverse proxy (`X-Forwarded-For` / `X-Real-IP`).
- **📦 Request body limit** — uploads capped at 25 MB.
- **🗃️ Auto-migrations** — schema is applied on startup via `sqlx::migrate!`.
- **⚡ Batched queries** — post media is loaded in one query (no N+1).

## 🛠️ Tech Stack

| Concern | Choice |
|---|---|
| Language | **Rust** (edition 2021) |
| HTTP framework | **axum 0.8** (+ multipart) |
| Async runtime | **tokio** |
| Database | **PostgreSQL** via **SQLx 0.8** (async, `runtime-tokio-rustls`) |
| Auth | **jsonwebtoken** (HS256 JWT) + constant-time PIN check |
| Image processing | **image** crate (JPEG/PNG/GIF/WebP) |
| Rate limiting | **tower_governor** |
| Middleware | **tower-http** (CORS, static file serving, tracing, body limit) |
| Config | **dotenvy** |
| Deploy | **Docker** (multi-stage build) |

## 🏗️ Architecture

A single axum `Router` composes a public API, admin-gated writes, a static `/uploads` file service, and a `/health` probe. Shared state (`Arc<Inner>`) carries the Postgres pool, JWT secret, admin PIN, and upload directory.

```
Client (Reaper PWA)
   │  /api/*   ·   /uploads/*
   ▼
axum Router
   ├── layers:  body-limit (25MB) → global governor → tracing → CORS
   │
   ├── /health                     public probe
   ├── /api/auth/login             PIN → JWT   (strict login governor)
   ├── /api/auth/me                verify token
   ├── /api/profile                GET public · PUT admin
   ├── /api/posts …                reads public · create/delete/pin admin
   ├── /api/posts/{id}/like|repost|view   anonymous counters
   ├── /api/hashtags/{tag}/posts   public tag feed
   ├── /api/media                  admin upload → EXIF-stripped re-encode
   └── /uploads/*                  ServeDir (static media)
        │
        ▼
   PostgreSQL  (profile · posts · media · hashtags · post_hashtags)
```

Source layout:

- **`main.rs`** — bootstrap: env, DB pool, migrations, governors, router, serve.
- **`config.rs`** — `Inner` shared state (`Arc`-wrapped).
- **`auth.rs`** — PIN compare, JWT issue/verify, and the `Admin` extractor that gates write routes.
- **`error.rs`** — unified `AppError` → HTTP response mapping.
- **`models.rs`** — `Post`, `Media`, `Profile`, `PostOut` (SQLx `FromRow` + `Serialize`).
- **`routes/`** — `session`, `profile`, `posts`, `media`.

## 🔒 Security notes

- **PIN → JWT single-author auth.** There are no user accounts. A single `ADMIN_PIN` is compared in **constant time** (`pin_matches`) to resist timing leaks, then exchanged for a signed JWT (`sub: "admin"`, configurable expiry). Every write route requires that token via the `Admin` request extractor; failures return `401`.
- **EXIF / metadata stripping.** All uploaded images are decoded and re-encoded before being written to disk, which discards EXIF (including geolocation) and any other embedded metadata. Animated **GIFs are passed through** unmodified so their animation survives; other formats are normalized to JPEG/PNG.
- **Brute-force protection.** The `/auth/login` route sits behind a dedicated strict rate limiter (burst 5, then ~1 attempt / 10s per IP).
- **Secrets live in the environment.** `JWT_SECRET` and `DATABASE_URL` are required at startup; **always override `ADMIN_PIN` and `JWT_SECRET`** with strong values in production. Never commit a real `.env` — only `.env.example` is tracked.

## 🚀 Getting Started

### Prerequisites

- **Rust** 1.89+ (`cargo`)
- A reachable **PostgreSQL** instance
- (Optional) **Docker** for containerized deploy

### Configure

```bash
cp .env.example .env
# then edit .env — at minimum set a strong ADMIN_PIN and JWT_SECRET,
# and point DATABASE_URL at your Postgres.
```

Required / notable env vars:

| Variable | Purpose |
|---|---|
| `DATABASE_URL` | Postgres connection string **(required)** |
| `JWT_SECRET` | signing secret for session JWTs **(required)** |
| `ADMIN_PIN` | the single admin PIN (override the default!) |
| `JWT_EXPIRES_DAYS` | session lifetime (default `30`) |
| `UPLOAD_DIR` | where media is written (default `./uploads`) |
| `HOST` / `PORT` | bind address (default `0.0.0.0:8012`) |
| `RUST_LOG` | tracing filter |

### Run (local)

```bash
cargo run              # dev — runs migrations, then listens on :8012
cargo check            # fast type-check
cargo build --release  # optimized binary → target/release/reaper-api
```

Migrations in `migrations/` are applied automatically on startup.

### Run (Docker)

```bash
docker build -t reaper-api .
docker run --env-file .env -p 8012:8012 -v reaper_uploads:/data/uploads reaper-api
```

## 📁 Project Structure

```
Reaper-api/
├── src/
│   ├── main.rs           # bootstrap, router, middleware, rate limiting
│   ├── config.rs         # shared Inner state
│   ├── auth.rs           # PIN compare, JWT, Admin extractor
│   ├── error.rs          # AppError → HTTP mapping
│   ├── models.rs         # Post / Media / Profile / PostOut
│   └── routes/
│       ├── mod.rs        # hashtag extraction helper
│       ├── session.rs    # /auth/login, /auth/me
│       ├── profile.rs    # GET / PUT profile
│       ├── posts.rs      # timeline, threads, hashtags, engagement, writes
│       └── media.rs      # upload + EXIF-stripping re-encode
├── migrations/
│   └── 0001_init.sql     # profile · posts · media · hashtags schema
├── Dockerfile            # multi-stage Rust → debian-slim
├── Cargo.toml
└── .env.example
```

## 📸 Screenshots

> Screenshots coming soon.

## 📝 License

Released under the **[MIT License](./LICENSE)** — © 2026 codennomad.

<div align="center">
<br/>
<sub>The first Rust backend of the fleet. Escrevo em Rust, penso em binário.</sub>
</div>
