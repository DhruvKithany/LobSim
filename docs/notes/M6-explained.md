# M6 Explained: Optional Local API Service & Infrastructure Docs

## What Was Built

1. **Zero-Dependency Local HTTP API (`crates/api`):**
   - Uses `std::net::TcpListener` and a dedicated `std::sync::mpsc` worker thread so CPU-bound backtests never block socket accept/response threads.
   - Exposes `GET /healthz`, `POST /runs`, `GET /runs`, and `GET /runs/{id}`.
   - Enforces optional `X-API-Key` authentication (`LOBSIM_API_KEY`), `4096`-byte request body limit, `20,000`-event cap, sliding-window rate limit, and bounded in-memory run history (`64` entries).
   - Verified with an end-to-end TCP integration test (`api_auth_validation_and_async_run_lifecycle`) covering `/healthz`, `401 Unauthorized`, `400 Bad Request` bounds, `202 Accepted` async job enqueueing, and polling `/runs/run-1` to completion.

2. **Container & Architecture Documentation (`infra/`, `docs/deploy.md`):**
   - Added `infra/Dockerfile` (multi-stage non-root image) and `infra/docker-compose.yml` bound to `127.0.0.1:8080`.
   - Added `infra/main.tf` strictly as `$0` validate-only architecture documentation (never applied).
