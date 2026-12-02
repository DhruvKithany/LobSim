import { SimSnapshotSchema, type WorkerRequest, type WorkerResponse } from '../types/sim';

interface WasmExports {
  sim_init: (seed: bigint, stratId: number, paramA: number, paramB: number) => number;
  sim_step: (nSteps: number) => number;
  sim_submit_order: (side: number, orderType: number, price: number, qty: bigint) => number;
  sim_get_byte: (idx: number) => number;
}

let exportsRef: WasmExports | null = null;
const decoder = new TextDecoder();

function readJson(len: number): unknown {
  if (!exportsRef) throw new Error('WASM not initialized');
  const buf = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    buf[i] = exportsRef.sim_get_byte(i);
  }
  return JSON.parse(decoder.decode(buf));
}

async function ensureWasm(): Promise<WasmExports> {
  if (exportsRef) return exportsRef;
  const resp = await fetch('./lobsim_wasm.wasm');
  const bytes = await resp.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes);
  exportsRef = instance.exports as unknown as WasmExports;
  return exportsRef;
}

self.onmessage = async (e: MessageEvent<WorkerRequest>) => {
  try {
    const wasm = await ensureWasm();
    const msg = e.data;
    const t0 = performance.now();
    let len = 0;

    if (msg.type === 'init') {
      len = wasm.sim_init(BigInt(msg.seed), msg.stratId, msg.paramA, msg.paramB);
    } else if (msg.type === 'step') {
      len = wasm.sim_step(msg.nSteps);
    } else if (msg.type === 'submit') {
      len = wasm.sim_submit_order(msg.side, msg.orderType, msg.price, BigInt(msg.qty));
    }

    const opLatencyMs = performance.now() - t0;
    const parsed = SimSnapshotSchema.parse(readJson(len));
    const reply: WorkerResponse = { type: 'snapshot', data: parsed, opLatencyMs };
    self.postMessage(reply);
  } catch (err) {
    const reply: WorkerResponse = {
      type: 'error',
      message: err instanceof Error ? err.message : String(err),
    };
    self.postMessage(reply);
  }
};
