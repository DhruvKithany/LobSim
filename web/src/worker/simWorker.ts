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

function toSafeBigInt(val: number, label: string, min: number, max: number): bigint {
  if (!Number.isFinite(val) || !Number.isSafeInteger(val)) {
    throw new Error(`${label} must be a safe whole integer within [${min}, ${max}]`);
  }
  if (val < min || val > max) {
    throw new Error(`${label} must be between ${min} and ${max} (got ${val})`);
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

self.onmessage = async (e: MessageEvent<WorkerRequest>) => {
  try {
    const msg = e.data;
    const wasm = await ensureWasm(
      msg.type === 'init' || msg.type === 'bench' ? msg.wasmUrl : undefined,
    );

    if (msg.type === 'bench') {
      const nMeasured = Math.max(50_000, Math.min(1_000_000, Math.trunc(msg.nOps)));
      const trials = Math.max(1, Math.min(5, Math.trunc(msg.trials)));
      const prepared = wasm.sim_bench_prepare(nMeasured);
      const trialMsgsPerSec: number[] = [];
      const trialTotalsMs: number[] = [];
      let lastHash = 0n;

      for (let t = 0; t < trials; t++) {
        const tStart = performance.now();
        lastHash = wasm.sim_bench_run_slice(0, prepared);
        const totalMs = Math.max(performance.now() - tStart, 0.001);
        trialTotalsMs.push(totalMs);
        trialMsgsPerSec.push(prepared / (totalMs / 1_000));
        if (t + 1 < trials) {
          wasm.sim_bench_prepare(nMeasured);
        }
      }

      const sortedRates = [...trialMsgsPerSec].sort((a, b) => a - b);
      const sortedMs = [...trialTotalsMs].sort((a, b) => a - b);
      const midIdx = Math.floor(sortedRates.length / 2);
      const medianMsgsPerSec = sortedRates[midIdx];
      const medianTotalMs = sortedMs[midIdx];
      const result: BenchResult = {
        opsPerTrial: prepared,
        trials,
        trialMsgsPerSec,
        medianMsgsPerSec,
        minMsgsPerSec: sortedRates[0],
        maxMsgsPerSec: sortedRates[sortedRates.length - 1],
        medianTotalMs,
        meanNsPerOp: (medianTotalMs * 1_000_000) / prepared,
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
      const seedBig = toSafeBigInt(Math.trunc(msg.seed), 'Seed', 1, 999_999);
      len = wasm.sim_init(seedBig, msg.stratId, msg.paramA, msg.paramB);
    } else if (msg.type === 'step') {
      batchSteps = Math.max(1, Math.trunc(msg.nSteps));
      len = wasm.sim_step(batchSteps);
    } else if (msg.type === 'submit') {
      const pxBig = toSafeBigInt(msg.price, 'Price', 0, 100_000);
      const qtyBig = toSafeBigInt(msg.qty, 'Qty', 1, 10_000);
      len = wasm.sim_submit_order(msg.side, msg.orderType, pxBig, qtyBig);
    } else if (msg.type === 'cancel') {
      const idBig = toSafeBigInt(msg.orderId, 'Order ID', 1, Number.MAX_SAFE_INTEGER);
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
