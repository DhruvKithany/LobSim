PROJECT
Build a trading simulator platform in Rust: a limit-order-book matching engine,
an event-driven backtester with statistically honest metrics, and a dense
traditional-fintech-style web dashboard where the engine runs LIVE IN THE
BROWSER via WebAssembly. This is a portfolio project for fintech/SWE internship
applications. Quality bar: a reviewer who opens the repo concludes "this person
understands market microstructure and production engineering," and the UI looks
like real trading software, not a generated template. It is a SIMULATION ONLY:
no brokerages, no real orders, no financial advice. Say so in the README.
Choose a plain technical project name yourself (no puns, nothing AI-flavored)
and record it in an ADR.

TOTAL COST MUST BE $0
- No paid services, no cloud accounts, no credit cards. Free tools only: Rust
  toolchain, Node, GitHub Actions (public repo), GitHub Pages.
- Public demo = static site on GitHub Pages. The engine and backtester are
  compiled to WASM and run client-side in a Web Worker. Precomputed backtest
  reports ship as static JSON generated in CI.
- Do NOT create or require AWS/GCP/Azure or any hosting account. Terraform may
  exist in infra/ purely as architecture documentation, validated in CI with
  `terraform validate` if available, NEVER applied.

AUTONOMY RULES (most important section)
You run this project end to end on your own. Do NOT ask me questions or wait for
approval between steps or milestones. Make decisions yourself.
1. First write PLAN.md (milestones + acceptance checks) and PROGRESS.md (a
   running log). Update PROGRESS.md after every milestone. If your context
   resets, read PROGRESS.md and continue where it says.
2. Decide ambiguities yourself, pick the most standard/defensible option, and
   record it as a half-page ADR in docs/adr/. Never block on a question.
3. Self-verify: after each milestone run the full test suite, clippy, fmt, and
   that milestone's acceptance checks. Loop (fix, rerun) until green.
4. If stuck on one problem after 5 genuine attempts, write what failed in
   docs/known-issues.md, cut the smallest piece of scope that unblocks you, and
   keep going. Never stall, never stop at "need input."
5. Only stop for a true hard blocker: something needing MY credentials or a
   manual click on my GitHub account. Collect those in a final section "MANUAL
   STEPS FOR ME" in PROGRESS.md and finish everything else first.
6. Commit after every milestone with conventional commit messages. Never commit
   secrets. Never run destructive commands outside the repo.
7. If the network is unavailable or a dataset download fails, fall back to
   synthetic data only, note it in docs, and continue.
8. Work through ALL milestones in order in one run, then give the final summary.

WORKING RULES
- NO FAKE NUMBERS. Every figure in README/docs must be produced by a script in
  the repo (command + hardware noted). If it can't be measured, say so.
- No todo!()/unimplemented!()/placeholder code in anything marked done. If scope
  slips, cut features, not quality, and log it.
- Money is integer math: newtypes Price(i64 ticks), Qty(u64 lots), OrderId(u64),
  SeqNo(u64). Floats only in analytics, never in matching or accounting. Use
  checked arithmetic where overflow is possible.
- Determinism: same input log + same seed => byte-identical output. Seeded RNG
  (rand_chacha). No wall-clock time in the engine/backtester (simulated
  timestamps only). Never depend on HashMap iteration order.
- Pin the toolchain (rust-toolchain.toml) and dependencies. Justify each
  dependency in one line in docs/dependencies.md. Run cargo deny + cargo audit
  in CI.
- I'm still learning Rust: prefer clear idiomatic code over clever code and
  comment any non-obvious ownership/lifetime decision.
- For every milestone write docs/notes/Mx-explained.md: key design decisions and
  tradeoffs, invariants relied on, and 5 interview questions with answers, so I
  can study afterward. Generate these without waiting for me.

WORKSPACE (Cargo workspace + web app)
  crates/lob        matching engine library (no I/O, #![forbid(unsafe_code)])
  crates/flow       synthetic order-flow generator + data loaders
  crates/backtest   backtester, strategies, accounting, metrics
  crates/wasm       wasm-bindgen wrapper exposing engine + sim to the browser
  crates/cli        replay / bench / report tool
  crates/api        OPTIONAL local axum + SQLite service (not deployed)
  web/              React + TypeScript + Vite dashboard
  infra/            Dockerfile, compose, Terraform docs (validate only)
  docs/             architecture, ADRs, notes, results, screenshots

==============================================================================
M0 SCAFFOLDING
==============================================================================
Workspace, rustfmt, clippy with warnings denied, cargo deny, release profile
(lto = "fat", codegen-units = 1, panic = "abort"), CI skeleton (fmt, clippy,
test), README skeleton with a Mermaid architecture diagram.

==============================================================================
M1 MATCHING ENGINE (crate lob) -- spend the most effort here
==============================================================================
Semantics:
- Single instrument, price-time priority (FIFO per level).
- Order types: Limit (GTC), Market, IOC, FOK, PostOnly (reject if it would
  cross). Operations: new, cancel, modify.
- Modify: reducing quantity keeps queue priority; changing price or increasing
  quantity loses it (cancel/replace). Document it.
- Validate tick/lot size; explicit RejectReason enum. Optional self-trade
  prevention (cancel-newest), configurable. Trade price = resting order's price.
  Partial fills supported.
- Events: Ack, Reject(reason), Fill, Trade, CancelAck, ModifyAck, BookDelta,
  each with a monotonic SeqNo.
Data structures (justify in an ADR):
- Fixed-range price ladder indexed by tick offset + occupied-level bitmap using
  leading_zeros/trailing_zeros to find best bid/ask quickly.
- Orders in a preallocated arena (Vec<Order>) addressed by u32 handles; per-level
  FIFO is an intrusive doubly-linked list over handles (no Rc, no RefCell, no raw
  pointers). Open-addressing order-id map.
- Zero heap allocation on the hot path, proven by a counting global allocator in
  a test. Single-threaded core, no locks.
Testing (this is what makes it credible):
- Unit tests for every order type and edge case (empty book, multi-level sweep,
  FOK failing with no side effects, modify priority rules).
- A deliberately simple reference implementation (BTreeMap<Price,
  VecDeque<Order>>) for DIFFERENTIAL TESTING with proptest: random message
  sequences must yield identical event streams in both.
- Invariants checked after every message in test builds: book never crossed,
  level totals equal sums of resting quantities, filled + remaining + cancelled
  = original quantity, FIFO respected, no overflow.
- cargo-fuzz target on the binary message decoder (short smoke run in CI).
- Documented binary message-log format and a CLI `replay input.bin` that outputs
  events and a final state hash, used as a golden test.
Done when: differential, property, fuzz-smoke and golden tests pass.

==============================================================================
M2 BENCHMARKS AND OPTIMIZATION
==============================================================================
- criterion + a custom harness recording per-op latency into an hdrhistogram:
  report p50/p99/p99.9/max and msgs/sec with CPU, rustc version, flags. Warm up
  and subtract timer overhead. Configurable workload mix (default 45% passive
  limit, 40% cancel, 10% aggressive, 5% modify) and book depth.
- Compare against the naive reference engine. Profile (perf or cargo-flamegraph
  if available, else documented manual profiling) and document at least three
  real optimizations with before/after numbers (arena layout, avoiding hash
  lookups, branch reduction, struct packing, prefetch). Memory report: bytes per
  resting order, peak RSS.
- Also benchmark the WASM build (Node or headless browser) and report native vs
  WASM throughput.
Done when: docs/results/engine-benchmarks.md is generated by one command.

==============================================================================
M3 ORDER FLOW AND DATA (crate flow)
==============================================================================
- Seeded synthetic generator: Poisson arrivals for limit/market/cancel;
  heavy-tailed limit-price offsets from mid; lognormal sizes; cancel hazard
  depending on distance from mid and queue age. Parameters in a TOML file.
- Loader that converts ONE free public dataset (a LOBSTER sample or Binance
  public historical data dumps) into the engine message format. Verify and cite
  the license; state plainly what the dataset lacks (e.g. L2 only => no true
  queue position).
- Comparison report of synthetic vs real (spread distribution, depth profile,
  size distribution, signed order-flow autocorrelation), including where the
  synthetic data fails to match.
Done when: both sources produce replayable logs and the report exists.

==============================================================================
M4 BACKTESTER (crate backtest)
==============================================================================
- Event-driven Strategy trait: receives market events and book state, emits
  orders, receives fills. Strategy orders go through the same engine.
- TWO MODES, clearly separated and documented:
  (a) Simulation: strategy trades against synthetic background flow through the
      real engine, so it consumes liquidity and moves the book.
  (b) Replay: historical data, no market impact, conservative queue-position/
      fill model, configurable latency and fees/rebates; state limitations
      loudly.
- No lookahead: assert monotone timestamps; the strategy sees only data up to the
  current event plus its configured latency.
- Built-in strategies with validated parameters: (1) inventory-aware market
  maker (Avellaneda-Stoikov-style reservation price and spread), (2)
  order-flow-imbalance momentum, (3) TWAP/VWAP execution benchmark reporting
  implementation shortfall vs arrival price.
- Accounting: positions, cash, realized/unrealized PnL, fees; risk limits (max
  position, order rate) that reject orders.
- Metrics: PnL curve, Sharpe/Sortino (state annualization and sampling
  interval), max drawdown, turnover, fill rate, hit rate, post-fill adverse
  selection, inventory over time.
- Statistical honesty (my major is statistics, do this properly): stationary-
  bootstrap confidence intervals on Sharpe, walk-forward train/validation/test
  evaluation, sensitivity to fees and latency, and a short section on
  overfitting/multiple-testing risk. A negative result is fine and must be
  reported honestly.
- A CLI command generates a Markdown + JSON report per strategy with a fixed
  seed (these JSON files feed the frontend).
Done when: one command with a fixed seed reproduces every report.

==============================================================================
M5 WASM + FRONTEND (crate wasm, web/)  -- TRADITIONAL FINTECH TERMINAL LOOK
==============================================================================
Deployment is a static site on GitHub Pages: there is NO backend in production.
crates/wasm (wasm-bindgen + wasm-pack or wasm-bindgen-cli) exposes: create
engine, submit orders, step a simulation, read book/trades/fills/equity. It runs
inside a Web Worker so the UI never blocks. Frontend: React + TypeScript
(strict, no any) + Vite, TradingView lightweight-charts or uPlot, TanStack
Virtual for tables, Zustand or plain React context + reducers. No UI kit, no
heavy dashboard framework.

VISUAL IDENTITY
Target feel: Bloomberg Terminal / institutional order-management and risk-desk
software / a broker's pro platform. A tool a trader leaves open all day, not a
startup landing page. Dense, quiet, precise, information first, zero
decoration. Dark neutral workspace, tight tables, small type, monospaced
numbers, green/red used strictly for direction, sign, or side.

NEVER (each of these is a failure; they are the tells of AI-generated UIs):
- Gradients, glows, drop shadows, glassmorphism, blur, neon
- Large rounded corners, pill buttons, nested rounded cards, card grids with big
  padding, icon-in-a-circle feature blocks
- Hero sections, marketing copy, taglines, "Welcome," oversized headings,
  centered layouts, emoji, stock illustrations
- Purple/blue-to-pink palettes, the "dark mode with cyan accent" cliche
- Animated counters, looping animations, shimmer/skeleton pulses, parallax,
  scroll-triggered effects, bouncing or spring easing
- Placeholder data labeled "Revenue," "Users," "Growth"
- Generous whitespace. Padding is tight.
- Friendly voice or exclamation marks. Copy is terse and technical ("Fills",
  "Working orders", "Pos", "Avg px").

DESIGN TOKENS (define in one tokens.css; use nothing else; no raw hex elsewhere)
Dark theme default PLUS a light theme with the same token names, toggle persisted
in localStorage and respecting prefers-color-scheme:
  --bg-0:#0b0d10 workspace   --bg-1:#101318 panel   --bg-2:#161a20 header/hover
  --line:#232830             --line-strong:#323944
  --text-0:#d5d9df           --text-1:#9099a6        --text-2:#5f6874
  --accent:#d89a2b (amber; focus, selection, active tab; use sparingly)
  --up:#26a269               --down:#d64545          --warn:#c9a227
up/down colors ONLY mean direction/sign/side (bids tinted --up, asks --down in
the book). Never convey state by color alone: add +/- signs, B/S letters, or
text arrows.
Typography: ONE monospace family for all numbers, tables, and chrome (IBM Plex
Mono or JetBrains Mono, self-hosted via @fontsource, no external requests), plus
IBM Plex Sans for long-form text on ENG/DOC only. Base 12px, table cells 12px,
labels 11px uppercase with 0.04em tracking. font-variant-numeric: tabular-nums
on all numerals; numeric columns right-aligned with fixed, tick-aware decimals,
thousands separators, and a leading minus for negatives.
Shape: border-radius 0 everywhere except 2px on inputs/buttons. 1px borders, no
shadows. Spacing scale 2/4/8/12/16 only. Row height 20px in tables, 24px
controls, 28px top bar.
Motion: none by default. Only an 80ms flash on a changed price/size cell and
instant panel switches. Respect prefers-reduced-motion (disable the flash).

LAYOUT SYSTEM
- Fixed-viewport workspace, no page scroll. Top bar (28px): small plain-text
  wordmark, instrument symbol, simulation clock, mode badge "SIM"/"REPLAY",
  engine status, theme toggle.
- Left rail (40px, no icons): vertical text tabs MKT, RPT, BOOK, ENG, DOC with
  tooltips; active tab marked by a 2px accent bar.
- Panels separated by 1px lines, not floating cards, each with a 22px title bar
  (uppercase 11px title left, small actions right: pause/export CSV/maximize).
  Resizable via splitters (CSS grid + minimal pointer-events resizer; remember
  sizes in localStorage).
- Keyboard-first: "/" or Ctrl+K opens a plain text command bar to switch views
  and run commands; "?" shows a shortcut overlay. Everything reachable by
  keyboard, with a visible 1px accent focus outline (no glow).
- Desktop-first (min 1280px). Below 1024px collapse to stacked panels with a tab
  strip; usable, need not be pretty.

VIEWS (real engine/report data only; nothing mocked in production)
1. MKT Live simulation (WASM engine in a Web Worker)
   - Controls strip: built-in strategy select, validated parameter inputs
     (min/max), seed, speed (1x/10x/max), Start/Pause/Step/Reset. Users cannot
     upload code.
   - Order book ladder: ~20 levels per side; columns bid qty, bid px | ask px,
     ask qty; cumulative-size bars as flat low-opacity fills (no gradients);
     best bid/ask emphasized; spread and mid in a thin row between sides; own
     working orders marked with a letter and highlighted.
   - Time and sales tape: virtualized, newest on top; columns time, px, qty,
     side; color only px by aggressor direction; pause toggle.
   - Price chart: candles or line (toggle) with volume histogram below and B/S
     letter markers for strategy fills; price axis on the right, crosshair with
     a value readout.
   - Positions/PnL strip: position, avg px, realized, unrealized, fees, net PnL,
     inventory-limit usage as a thin bar.
   - Working orders and fills blotters: sortable, sticky header, virtualized,
     column resize, CSV export.
   - Equity curve + drawdown below, crosshair linked with the price chart.
   - Engine telemetry strip: events/sec, p50/p99 engine op latency measured in
     the worker via performance.now(), book depth, SeqNo, deterministic state
     hash. Label it honestly as browser timing.
2. RPT Reports gallery (precomputed JSON from the CLI)
   - Dense sortable list (strategy, mode, seed, date, headline metrics) with
     detail pane: parameters, metrics table (Sharpe with bootstrap CI, Sortino,
     max drawdown, turnover, fill rate, hit rate, adverse selection),
     equity+drawdown chart, inventory chart, fills blotter, fee x latency
     sensitivity as a numeric grid (no heatmap), walk-forward results.
   - "Reproduce" box with the exact CLI command and seed plus a copy button.
     Prominent limitations note for REPLAY mode.
3. BOOK Order-book playground
   - Manual order ticket (side, type, px, qty, TIF) validated against tick/lot
     rules, engine reject reasons shown verbatim; the book; an event log
     (Ack/Fill/Trade/Reject with SeqNo); a step-through "explain this match"
     view that highlights price-time priority.
4. ENG Engine: benchmark tables and design summary (data structures, invariants,
   testing methodology) rendered from generated JSON/Markdown, linking the repo
   and "how I know it's correct" doc. Sans font allowed, max 80ch lines,
   left-aligned.
5. DOC: short usage guide, keyboard shortcuts, disclaimers (simulation only, not
   financial advice, synthetic-data caveats, dataset license and citation).

DATA AND STATE
- Validate all report JSON with zod; show a clear error panel on schema mismatch.
- Typed worker message protocol with batching: snapshots to the UI at max 30 fps;
  never post a message per engine event.
- Hold 60 fps at speed "max": virtualized tables, memoized rows, canvas for the
  ladder/tape if needed. Do a profiling pass and record numbers in docs.
- Deterministic: same seed => same displayed results; always show the seed and
  state hash.
- No external network requests at runtime (fonts, charts, assets bundled); add a
  matching CSP meta tag.

ACCESSIBILITY AND QUALITY
- 4.5:1 text contrast in both themes (automated check), keyboard operability,
  proper table semantics, no aria-live on the high-frequency tape.
- Tests: Vitest + Testing Library (price/qty formatting, sign handling,
  tick-aware decimals, table sorting, worker protocol); one Playwright smoke
  test against the production build (page loads, sim starts, book renders,
  report opens) with an axe-core accessibility check.
- ESLint strict, Prettier, tsc --noEmit in CI. Bundle budget: initial JS < 250 KB
  gzip excluding the WASM module; lazy-load charts and WASM; record sizes in
  docs. Run Lighthouse on the built site and record results honestly.

FRONTEND SELF-REVIEW (do before declaring M5 done; fix every failure)
 [ ] grep CSS for gradient, box-shadow, backdrop-filter, blur, and radius above
     2px: zero hits
 [ ] No emoji or decorative icons in the DOM
 [ ] Every numeric column is tabular-nums and right-aligned
 [ ] Green/red only for direction/sign/side, always paired with a sign or letter
 [ ] No centered hero/heading, no card grid, no marketing copy
 [ ] No raw hex outside tokens.css; only the spacing scale
 [ ] Every view works keyboard-only
 [ ] No network requests at runtime (checked in the Playwright run)
 [ ] Screenshots of every view in both themes saved to docs/screenshots/
Then write docs/notes/frontend-explained.md (architecture, worker protocol,
rendering decisions, 5 interview questions with answers).

==============================================================================
M6 OPTIONAL LOCAL API (crate api)  -- not deployed
==============================================================================
axum + tokio + sqlx with SQLite (zero infra): POST /runs, GET /runs,
GET /runs/{id}, results endpoints, /healthz, OpenAPI via utoipa, tracing JSON
logs. API-key auth (hashed keys, constant-time compare), rate limits, hard caps
on run size/duration, strategies only from the built-in list. Backtests run on a
dedicated thread pool, never on the async executor. Dockerfile + docker compose
for local use, integration tests, and docs/deploy.md describing how it could be
deployed later.

==============================================================================
M7 CI/CD AND FREE DEPLOY
==============================================================================
GitHub Actions, public repo, free runners only: fmt, clippy -D warnings, tests,
Miri on tricky modules, fuzz smoke, cargo deny/audit, bench job (report only),
web lint/typecheck/tests, build WASM + web, generate report JSON, Playwright
smoke test, deploy to GitHub Pages (actions/deploy-pages), terraform validate on
infra/ if available.

==============================================================================
M8 DOCS AND POLISH
==============================================================================
- README: what it is, screenshots, architecture diagram, generated results table,
  quickstart, design decisions linking ADRs, limitations, "what I'd do next."
- docs/how-i-know-its-correct.md: differential tests, invariants, fuzzing, golden
  hashes.
- Final self-audit: every README claim paired with the command that proves it.
  Fix or delete anything unprovable.

STRETCH (only if everything above is done and green)
PyO3/maturin bindings, Hawkes-process order flow, stop and iceberg orders.

==============================================================================
FINAL OUTPUT
==============================================================================
When finished, give: a 10-line summary, the exact commands to run everything
locally, any scope you cut and why, and the MANUAL STEPS FOR ME list (e.g., push
to a public GitHub repo and enable Pages with "GitHub Actions" as the source).
