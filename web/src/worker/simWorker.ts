import {
  SimSnapshotSchema,
  type BenchResult,
  type WorkerRequest,
  type WorkerResponse,
} from '../types/sim';

interface WasmExports {
  sim_init: (seed: bigint, stratId: number, paramA: number, paramB: number) => number;
  sim_step: (nSteps: number) => number;
  sim_submit_order: (side: number, orderType: number, price: bigint, qty: bigint) => number;
  sim_cancel_order: (orderId: bigint) => number;
  sim_cancel_all_manual: () => number;
  sim_bench_prepare: (nMeasured: number) => number;
  sim_bench_run_slice: (start: number, count: number) => bigint;
  sim_get_byte: (idx: number) => number;
}

let exportsRef: WasmExports | null = null;
const decoder = new TextDecoder();

function toSafeBigInt(val: number, label: string, min: number): bigint {
  if (!Number.isFinite(val) || !Number.isInteger(val)) {
    throw new Error(`${label} must be a whole integer (got ${val})`);
  }
  if (val < min) {
    throw new Error(`${label} must be >= ${min} (got ${val})`);
  }
  return BigInt(val);
}

function readJson(len: number): unknown {
  if (!exportsRef) throw new Error('WASM not initialized');
  const buf = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    buf[i] = exportsRef.sim_get_byte(i);
  }
  return JSON.parse(decoder.decode(buf));
}

async function ensureWasm(wasmUrl?: string): Promise<WasmExports> {
  if (exportsRef) return exportsRef;
  const url = wasmUrl ?? new URL('/lobsim_wasm.wasm', self.location.origin).href;
  const resp = await fetch(url);
  if (!resp.ok) {
    throw new Error(`Failed to fetch WASM (${resp.status}) from ${url}`);
  }
  const bytes = await resp.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes);
  exportsRef = instance.exports as unknown as WasmExports;
  return exportsRef;
}

function percentile(sorted: number[], pct: number): number {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.round((sorted.length - 1) * pct));
  return sorted[idx];
}

self.onmessage = async (e: MessageEvent<WorkerRequest>) => {
  try {
    const msg = e.data;
    const wasm = await ensureWasm(
      msg.type === 'init' || msg.type === 'bench' ? msg.wasmUrl : undefined,
    );

    if (msg.type === 'bench') {
      const nMeasured = Math.max(10_000, Math.min(200_000, Math.trunc(msg.nOps)));
      const prepared = wasm.sim_bench_prepare(nMeasured);
      const sliceSize = 1_000;
      const sliceUsPerOp: number[] = [];
      let lastHash = 0n;
      const tStart = performance.now();
      for (let off = 0; off < prepared; off += sliceSize) {
        const count = Math.min(sliceSize, prepared - off);
        const s0 = performance.now();
        lastHash = wasm.sim_bench_run_slice(off, count);
        const dtMs = performance.now() - s0;
        sliceUsPerOp.push((dtMs * 1_000) / count);
      }
      const totalMs = Math.max(performance.now() - tStart, 0.001);
      sliceUsPerOp.sort((a, b) => a - b);
      const result: BenchResult = {
        ops: prepared,
        sliceSize,
        totalMs,
        msgsPerSec: prepared / (totalMs / 1_000),
        meanNsPerOp: (totalMs * 1_000_000) / prepared,
        sliceP50UsPerOp: percentile(sliceUsPerOp, 0.5),
        sliceP99UsPerOp: percentile(sliceUsPerOp, 0.99),
        hash: `0x${lastHash.toString(16).padStart(16, '0')}`,
        userAgent: typeof navigator !== 'undefined' ? navigator.userAgent : 'Web Worker',
        measuredAt: new Date().toISOString(),
      };
      self.postMessage({ type: 'bench', result } satisfies WorkerResponse);
      return;
    }

    const t0 = performance.now();
    let len = 0;
    let batchSteps = 0;

    if (msg.type === 'init') {
      const seedBig = toSafeBigInt(Math.trunc(msg.seed), 'Seed', 1);
      len = wasm.sim_init(seedBig, msg.stratId, msg.paramA, msg.paramB);
    } else if (msg.type === 'step') {
      batchSteps = Math.max(1, Math.trunc(msg.nSteps));
      len = wasm.sim_step(batchSteps);
    } else if (msg.type === 'submit') {
      const pxBig = toSafeBigInt(msg.price, 'Price', 0);
      const qtyBig = toSafeBigInt(msg.qty, 'Qty', 1);
      len = wasm.sim_submit_order(msg.side, msg.orderType, pxBig, qtyBig);
    } else if (msg.type === 'cancel') {
      const idBig = toSafeBigInt(msg.orderId, 'Order ID', 1);
      len = wasm.sim_cancel_order(idBig);
    } else if (msg.type === 'cancelAllManual') {
      len = wasm.sim_cancel_all_manual();
    }

    const opLatencyMs = performance.now() - t0;
    const parsed = SimSnapshotSchema.parse(readJson(len));
    const reply: WorkerResponse = {
      type: 'snapshot',
      kind: msg.type,
      data: parsed,
      opLatencyMs,
      batchSteps,
    };
    self.postMessage(reply);
  } catch (err) {
    const reply: WorkerResponse = {
      type: 'error',
      message: err instanceof Error ? err.message : String(err),
    };
    self.postMessage(reply);
  }
};
