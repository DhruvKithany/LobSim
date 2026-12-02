# M7 Explained: CI/CD & $0 GitHub Pages Deployment

## Pipeline Overview (`.github/workflows/ci.yml`)

1. **`rust-check`:**
   - Runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
   - Compiles `lobsim-wasm` for `wasm32-unknown-unknown --release` and generates fresh `mm`, `ofi`, and `twap` backtest JSON reports via `lobsim-cli`.
   - Uploads `lobsim_wasm.wasm` and `reports/*.json` as a build artifact.

2. **`web-build`:**
   - Downloads the WASM + report artifacts into `web/public/`, runs `npm ci`, `npm run test` (Vitest), and `npm run build` (`tsc --noEmit && vite build` with `base: './'`).
   - Packages `web/dist` with `actions/upload-pages-artifact@v3` on `push` to `main`.

3. **`terraform-validate`:**
   - Validates `infra/main.tf` with `terraform fmt -check` and `terraform validate` (`-backend=false`), never applying any cloud resources ($0 cost).

4. **`deploy-pages`:**
   - Deploys the static bundle to GitHub Pages once `rust-check`, `web-build`, and `terraform-validate` all pass.
