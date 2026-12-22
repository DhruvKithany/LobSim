import { z } from 'zod';

export const TradeSchema = z.object({
  ts: z.number(),
  px: z.number(),
  qty: z.number(),
  side: z.enum(['B', 'S']),
});

export const OpenOrderSchema = z.object({
  id: z.number(),
  side: z.enum(['BUY', 'SELL']),
  px: z.number(),
  orig_qty: z.number(),
  leaves_qty: z.number(),
  role: z.enum(['MANUAL', 'STRAT']),
});

export type OpenOrder = z.infer<typeof OpenOrderSchema>;

export const EventRowSchema = z.object({
  seq: z.number(),
  owner: z.enum(['MANUAL', 'STRAT', 'FLOW']),
  kind: z.enum(['ACK', 'CXL', 'REJECT', 'RISK', 'STP']),
  msg: z.string(),
});

export type EventRow = z.infer<typeof EventRowSchema>;

export const BlotterEntrySchema = z.object({
  seq: z.number(),
  ts: z.number(),
  id: z.number(),
  side: z.string(),
  type: z.string(),
  px: z.number(),
  qty: z.number(),
  filled_qty: z.number(),
  role: z.enum(['MANUAL', 'STRAT']),
  status: z.enum(['RESTING', 'PARTIAL', 'FILLED', 'CANCELLED', 'REJECT', 'RISK_REJECT']),
  detail: z.string(),
});

export type BlotterEntry = z.infer<typeof BlotterEntrySchema>;

export const SimSnapshotSchema = z.object({
  cursor: z.number(),
  total_steps: z.number(),
  last_seq: z.number(),
  active_orders: z.number(),
  state_hash: z.string(),
  book_hash: z.string(),
  mid: z.number().nullable(),
  two_sided: z.boolean(),
  pos: z.number(),
  max_position: z.number(),
  max_manual_qty: z.number(),
  strategy_interval: z.number(),
  twap_target: z.number(),
  maker_fee_bps: z.number(),
  taker_fee_bps: z.number(),
  open_bid_qty: z.number(),
  open_ask_qty: z.number(),
  equity: z.number(),
  fees: z.number(),
  risk_rejects: z.number(),
  exchange_rejects: z.number(),
  stp_rejects: z.number(),
  flow_stp_rejects: z.number(),
  flow_other_rejects: z.number(),
  stale_cancels_skipped: z.number(),
  bid_levels_total: z.number(),
  ask_levels_total: z.number(),
  total_bid_qty: z.number(),
  total_ask_qty: z.number(),
  seed: z.number(),
  strat_id: z.number(),
  param_a: z.number(),
  param_b: z.number(),
  bids: z.array(z.tuple([z.number(), z.number()])),
  asks: z.array(z.tuple([z.number(), z.number()])),
  trades: z.array(TradeSchema),
  equity_curve: z.array(z.number()),
  equity_cursors: z.array(z.number()),
  events: z.array(EventRowSchema),
  open_orders: z.array(OpenOrderSchema),
  blotter: z.array(BlotterEntrySchema),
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
  fee_sweep_kind: z.enum(['maker', 'taker']).default('taker'),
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

export interface BenchResult {
  opsPerTrial: number;
  trials: number;
  trialMsgsPerSec: number[];
  medianMsgsPerSec: number;
  minMsgsPerSec: number;
  maxMsgsPerSec: number;
  medianTotalMs: number;
  meanNsPerOp: number;
  hash: string;
  userAgent: string;
  measuredAt: string;
}

export interface StrategyParamMeta {
  label: string;
  shortLabel: string;
  unit: string;
  min: number;
  max: number;
  step: number;
  defaultValue: number;
  desc: string;
}

export interface StrategyMeta {
  id: number;
  code: string;
  name: string;
  summary: string;
  paramA: StrategyParamMeta;
  paramB: StrategyParamMeta;
}

export const STRATEGIES: StrategyMeta[] = [
  {
    id: 0,
    code: 'AS-MM',
    name: 'Avellaneda-Stoikov MM',
    summary: 'Cancel/replaces PostOnly bid/ask quotes around inventory-skewed reservation price.',
    paramA: {
      label: 'Half-Spread',
      shortLabel: 'HSPR',
      unit: 'ticks',
      min: 1,
      max: 20,
      step: 0.5,
      defaultValue: 2,
      desc: 'Quoted distance from reservation price to bid/ask (1–20 ticks).',
    },
    paramB: {
      label: 'Inv Skew',
      shortLabel: 'SKEW',
      unit: 'tk/lot',
      min: 0,
      max: 2,
      step: 0.05,
      defaultValue: 0.25,
      desc: 'Reservation price shift per lot of net inventory (0–2 ticks/lot).',
    },
  },
  {
    id: 1,
    code: 'OFI',
    name: 'OFI Momentum',
    summary: 'Fires aggressive IOC orders when net order-flow imbalance breaches threshold.',
    paramA: {
      label: 'OFI Thresh',
      shortLabel: 'THR',
      unit: 'lots',
      min: 5,
      max: 200,
      step: 5,
      defaultValue: 25,
      desc: 'Minimum signed order-flow imbalance to trigger entry (5–200 lots).',
    },
    paramB: {
      label: 'Order Qty',
      shortLabel: 'QTY',
      unit: 'lots',
      min: 1,
      max: 50,
      step: 1,
      defaultValue: 5,
      desc: 'IOC order size per momentum signal (1–50 lots).',
    },
  },
  {
    id: 2,
    code: 'TWAP',
    name: 'TWAP Execution',
    summary: 'Accumulates 60-lot target via scheduled IOC slices at fixed intervals.',
    paramA: {
      label: 'Slice Qty',
      shortLabel: 'SLICE',
      unit: 'lots',
      min: 1,
      max: 20,
      step: 1,
      defaultValue: 5,
      desc: 'Maximum lots requested per scheduled IOC slice (1–20 lots).',
    },
    paramB: {
      label: 'Interval',
      shortLabel: 'INTV',
      unit: 'ms',
      min: 50,
      max: 1000,
      step: 50,
      defaultValue: 150,
      desc: 'Simulated time interval between child IOC slices (50–1000 ms; ~167 ms per strategy tick).',
    },
  },
];

export interface HeatmapColumn {
  cursor: number;
  mid: number | null;
  bids: Array<[number, number]>;
  asks: Array<[number, number]>;
}

export type WorkerRequest =
  | { type: 'init'; seed: number; stratId: number; paramA: number; paramB: number; wasmUrl?: string }
  | { type: 'step'; nSteps: number }
  | { type: 'submit'; side: 0 | 1; orderType: number; price: number; qty: number }
  | { type: 'cancel'; orderId: number }
  | { type: 'cancelAllManual' }
  | { type: 'bench'; nOps: number; trials: number; wasmUrl?: string };

export type WorkerResponse =
  | {
      type: 'snapshot';
      kind: 'init' | 'step' | 'submit' | 'cancel' | 'cancelAllManual';
      data: SimSnapshot;
      opLatencyMs: number;
      batchSteps: number;
    }
  | { type: 'bench'; result: BenchResult }
  | { type: 'error'; message: string };
