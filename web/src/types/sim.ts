import { z } from 'zod';

export const TradeSchema = z.object({
  ts: z.number(),
  px: z.number(),
  qty: z.number(),
  side: z.enum(['B', 'S']),
});

export const SimSnapshotSchema = z.object({
  cursor: z.number(),
  active_orders: z.number(),
  state_hash: z.string(),
  mid: z.number(),
  pos: z.number(),
  equity: z.number(),
  fees: z.number(),
  bids: z.array(z.tuple([z.number(), z.number()])),
  asks: z.array(z.tuple([z.number(), z.number()])),
  trades: z.array(TradeSchema),
  equity_curve: z.array(z.number()),
  events: z.array(z.string()),
});

export type SimSnapshot = z.infer<typeof SimSnapshotSchema>;

export const BacktestReportSchema = z.object({
  strategy: z.string(),
  mode: z.string(),
  seed: z.number(),
  state_hash: z.string(),
  total_pnl: z.number(),
  sharpe: z.number(),
  sharpe_ci_low: z.number(),
  sharpe_ci_high: z.number(),
  sortino: z.number(),
  max_drawdown: z.number(),
  turnover: z.number(),
  orders_submitted: z.number(),
  orders_rejected_risk: z.number(),
  fill_rate: z.number(),
  adverse_selection_ticks: z.number(),
  final_position: z.number(),
  walk_forward_sharpes: z.tuple([z.number(), z.number(), z.number()]),
  equity_curve: z.array(z.number()),
  drawdown_curve: z.array(z.number()),
  inventory_curve: z.array(z.number()),
  sensitivity_grid: z.array(
    z.object({
      fee_bps: z.number(),
      latency_ns: z.number(),
      net_pnl: z.number(),
    }),
  ),
  fills: z.array(
    z.object({
      ts_ns: z.number(),
      side: z.enum(['B', 'S']),
      px: z.number(),
      qty: z.number(),
      fee: z.number(),
      maker: z.boolean(),
    }),
  ),
});

export type BacktestReport = z.infer<typeof BacktestReportSchema>;

export type WorkerRequest =
  | { type: 'init'; seed: number; stratId: number; paramA: number; paramB: number; wasmUrl?: string }
  | { type: 'step'; nSteps: number }
  | { type: 'submit'; side: 0 | 1; orderType: number; price: number; qty: number };

export type WorkerResponse =
  | { type: 'ready' }
  | { type: 'snapshot'; data: SimSnapshot; opLatencyMs: number }
  | { type: 'error'; message: string };
