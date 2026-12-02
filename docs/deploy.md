# Deployment & Operations Guide

## Public Demo ($0 — GitHub Pages)
The public LobSim terminal runs **100% client-side** in a browser Web Worker via `lobsim_wasm.wasm` plus precomputed static JSON reports generated in CI. There is no paid cloud backend, database, or hosting account.

1. CI builds `lobsim-wasm` (`--target wasm32-unknown-unknown --release`), copies `lobsim_wasm.wasm` and freshly generated CLI reports into `web/public/`, runs `npm run test && npm run build`, and deploys `web/dist/` via `actions/deploy-pages`.

## Optional Local API Service (`crates/api`)
For local batch runs over HTTP:

```bash
LOBSIM_API_KEY=local-dev cargo run --release -p lobsim-api
```

Endpoints:
- `GET /healthz` — health check (`{"status":"ok","engine_abi":1}`)
- `POST /runs` — enqueue backtest (`{"strategy":"mm|ofi|twap","seed":42,"n_events":4000}`), requires `X-API-Key` when `LOBSIM_API_KEY` is set
- `GET /runs` — list run summaries
- `GET /runs/{id}` — retrieve run status or full JSON report

## Local Containerized Run
```bash
docker compose -f infra/docker-compose.yml up --build
```
