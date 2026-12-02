export function formatPrice(ticks: number, decimals = 0): string {
  return ticks.toLocaleString('en-US', {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  });
}

export function formatQty(lots: number): string {
  return lots.toLocaleString('en-US');
}

export function formatSigned(val: number, decimals = 2): string {
  const prefix = val > 0 ? '+' : val < 0 ? '-' : '';
  const abs = Math.abs(val).toLocaleString('en-US', {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  });
  return `${prefix}${abs}`;
}

export function formatNsTime(ns: number): string {
  const ms = Math.floor(ns / 1_000_000);
  const s = Math.floor(ms / 1000) % 60;
  const m = Math.floor(ms / 60_000) % 60;
  const remMs = ms % 1000;
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}.${String(remMs).padStart(3, '0')}`;
}
