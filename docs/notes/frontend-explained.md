# Frontend Architecture & Design Notes

## Visual System (`web/src/styles/tokens.css`)
- **Single-Source Tokens:** All colors live in `tokens.css` with `:root` (dark default) and `[data-theme="light"]`. No raw hex values appear in components or `terminal.css`.
- **Anti-Vibe-Code Constraints Enforced:**
  - Zero `gradient`, `box-shadow`, `backdrop-filter`, or `blur()`.
  - Hairline `1px solid var(--line)` panel borders; `border-radius: 0` on panels/tables/badges, `2px` max on interactive inputs/buttons.
  - Strictly `IBM Plex Mono` (`font-variant-numeric: tabular-nums`) for prices, quantities, PnL, timestamps, and hashes; `IBM Plex Sans` for terse labels.
  - `--up` / `--down` reserved strictly for bid/ask side, price direction, and PnL sign; `--accent` reserved for active tab, focus ring, and primary action.

## Data Flow (Zero Backend Required)
- **Live Mode (`MKT`, `BOOK`):** User actions post typed commands to `simWorker.ts`, which calls exported WASM functions (`sim_init`, `sim_step`, `sim_submit_order`), reads the UTF-8 JSON snapshot via `sim_get_byte`, and posts parsed `SimSnapshot` state back to React.
- **Report Mode (`RPT`):** Fetches static JSON files generated in CI (`public/reports/*.json`) with no external API calls.
