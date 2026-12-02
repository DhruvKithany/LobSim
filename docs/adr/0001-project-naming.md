# ADR 0001: Project Naming

## Status
Accepted

## Context
We need a plain, descriptive technical name for the Rust limit-order-book matching engine, event-driven backtester, and WASM trading simulator platform. No puns, no hype, and nothing AI-flavored.

## Decision
Name the project **LobSim** (Limit Order Book Simulator), with Cargo workspace crates `lob`, `flow`, `backtest`, `lobsim-wasm`, `lobsim-cli`, and `lobsim-api`.

## Consequences
- Clear, domain-accurate naming across crate imports, CLI binaries, and repository URLs.
- Signals simulation-only scope immediately without ambiguity.
