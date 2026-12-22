import { useEffect, useRef, useState } from 'react';
import type { HeatmapColumn } from '../types/sim';
import { formatPrice, formatQty } from '../utils/format';

interface LiquidityHeatmapProps {
  columns: HeatmapColumn[];
  theme: 'dark' | 'light';
}

export function LiquidityHeatmap({ columns, theme }: LiquidityHeatmapProps) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 480, h: 160 });
  const [hoverInfo, setHoverInfo] = useState<string>('');
  const boundsRef = useRef<{ minPx: number; maxPx: number; plotW: number; plotH: number; colW: number }>({
    minPx: 9980,
    maxPx: 10020,
    plotW: 400,
    plotH: 130,
    colW: 20,
  });

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      setSize({
        w: Math.max(180, Math.round(rect.width)),
        h: Math.max(110, Math.round(rect.height)),
      });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = size.w * dpr;
    canvas.height = size.h * dpr;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const styles = getComputedStyle(document.documentElement);
    const bg = styles.getPropertyValue('--bg-0').trim();
    const line = styles.getPropertyValue('--line').trim();
    const lineStrong = styles.getPropertyValue('--line-strong').trim();
    const text1 = styles.getPropertyValue('--text-1').trim();
    const text2 = styles.getPropertyValue('--text-2').trim();
    const upRgb = styles.getPropertyValue('--up-rgb').trim();
    const downRgb = styles.getPropertyValue('--down-rgb').trim();
    const midColor = styles.getPropertyValue('--mid-line').trim();

    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, size.w, size.h);

    const padL = 8;
    const padR = 54;
    const padT = 8;
    const padB = 18;
    const plotW = Math.max(40, size.w - padL - padR);
    const plotH = Math.max(40, size.h - padT - padB);

    if (columns.length === 0) {
      ctx.strokeStyle = line;
      ctx.strokeRect(padL, padT, plotW, plotH);
      ctx.fillStyle = text2;
      ctx.font = '11px "IBM Plex Mono", monospace';
      ctx.textAlign = 'center';
      ctx.fillText('No snapshots yet — press START or STEP', padL + plotW / 2, padT + plotH / 2);
      return;
    }

    // Determine price range tightly around actual resting depth & valid mids.
    let minPx = Number.POSITIVE_INFINITY;
    let maxPx = Number.NEGATIVE_INFINITY;
    let maxQty = 10;
    for (const col of columns) {
      if (col.mid !== null) {
        minPx = Math.min(minPx, Math.floor(col.mid) - 6);
        maxPx = Math.max(maxPx, Math.ceil(col.mid) + 6);
      }
      for (const [px, q] of col.bids) {
        minPx = Math.min(minPx, px);
        maxPx = Math.max(maxPx, px);
        if (q > maxQty) maxQty = q;
      }
      for (const [px, q] of col.asks) {
        minPx = Math.min(minPx, px);
        maxPx = Math.max(maxPx, px);
        if (q > maxQty) maxQty = q;
      }
    }
    if (!Number.isFinite(minPx) || !Number.isFinite(maxPx)) {
      minPx = 9985;
      maxPx = 10015;
    }
    // Clamp extreme outlier ticks so core depth fills vertical canvas cleanly.
    const latestValid = [...columns].reverse().find((c) => c.mid !== null)?.mid ?? (minPx + maxPx) * 0.5;
    minPx = Math.max(Math.round(latestValid) - 24, minPx);
    maxPx = Math.min(Math.round(latestValid) + 24, maxPx);
    if (maxPx - minPx < 12) {
      const c = Math.round((minPx + maxPx) * 0.5);
      minPx = c - 6;
      maxPx = c + 6;
    }

    const rows = maxPx - minPx + 1;
    const rowH = plotH / rows;
    // Left-aligned progression with clean adaptive slot width so early frames are crisp.
    const totalSlots = Math.max(columns.length, 16);
    const colW = plotW / totalSlots;
    boundsRef.current = { minPx, maxPx, plotW, plotH, colW };

    // Clean rounded price gridlines (higher price at top, lower price at bottom).
    const rawStep = rows / 4;
    const labelStep = rawStep <= 4 ? 5 : rawStep <= 9 ? 10 : 20;
    const firstTick = Math.ceil(minPx / labelStep) * labelStep;
    ctx.strokeStyle = line;
    ctx.lineWidth = 1;
    ctx.font = '10px "IBM Plex Mono", monospace';
    ctx.fillStyle = text1;
    ctx.textAlign = 'left';
    for (let px = firstTick; px <= maxPx; px += labelStep) {
      const y = padT + (maxPx - px) * rowH + rowH * 0.5;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(padL + plotW, y);
      ctx.stroke();
      ctx.fillText(formatPrice(px), padL + plotW + 5, y + 3);
    }

    // Subtle vertical frame slots when sparse
    ctx.strokeStyle = line;
    const slotTick = Math.max(1, Math.ceil(totalSlots / 8));
    for (let s = 0; s <= totalSlots; s += slotTick) {
      const x = padL + s * colW;
      ctx.beginPath();
      ctx.moveTo(x, padT);
      ctx.lineTo(x, padT + plotH);
      ctx.stroke();
    }

    // Flat quantized green (bid) / red (ask) resting depth cells, left -> right
    for (let ci = 0; ci < columns.length; ci++) {
      const col = columns[ci];
      const x = padL + ci * colW;
      const cellW = Math.max(1, Math.ceil(colW) - (colW > 8 ? 1 : 0));
      for (const [px, qty] of col.bids) {
        if (px < minPx || px > maxPx) continue;
        const alpha = Math.min(0.88, 0.16 + 0.72 * Math.sqrt(qty / maxQty));
        const y = padT + (maxPx - px) * rowH;
        ctx.fillStyle = `rgba(${upRgb}, ${alpha.toFixed(2)})`;
        ctx.fillRect(x, y, cellW, Math.max(1, Math.ceil(rowH)));
      }
      for (const [px, qty] of col.asks) {
        if (px < minPx || px > maxPx) continue;
        const alpha = Math.min(0.88, 0.16 + 0.72 * Math.sqrt(qty / maxQty));
        const y = padT + (maxPx - px) * rowH;
        ctx.fillStyle = `rgba(${downRgb}, ${alpha.toFixed(2)})`;
        ctx.fillRect(x, y, cellW, Math.max(1, Math.ceil(rowH)));
      }
    }

    // Mid-price trajectory overlay (breaks cleanly if any frame is one-sided).
    ctx.strokeStyle = midColor;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    let drawing = false;
    for (let ci = 0; ci < columns.length; ci++) {
      const col = columns[ci];
      if (col.mid === null) {
        drawing = false;
        continue;
      }
      const x = padL + (ci + 0.5) * colW;
      const clampedMid = Math.max(minPx, Math.min(maxPx, col.mid));
      const y = padT + (maxPx - clampedMid + 0.5) * rowH;
      if (!drawing) {
        ctx.moveTo(x, y);
        drawing = true;
      } else {
        ctx.lineTo(x, y);
      }
      if (columns.length === 1) {
        ctx.fillStyle = midColor;
        ctx.fillRect(x - 3, y - 1, 6, 2);
      }
    }
    ctx.stroke();

    // Right price spine & bottom axis
    ctx.strokeStyle = lineStrong;
    ctx.beginPath();
    ctx.moveTo(padL + plotW, padT);
    ctx.lineTo(padL + plotW, padT + plotH);
    ctx.stroke();

    ctx.fillStyle = text2;
    ctx.font = '9px "IBM Plex Mono", monospace';
    ctx.textAlign = 'left';
    ctx.fillText(`st=${columns[0].cursor}`, padL, size.h - 5);
    const lastX = Math.min(padL + plotW, padL + Math.max(0.5, columns.length) * colW);
    ctx.textAlign = lastX > padL + plotW * 0.65 ? 'right' : 'center';
    ctx.fillText(
      `st=${columns[columns.length - 1].cursor} (${columns.length}f)`,
      lastX > padL + plotW * 0.65 ? padL + plotW : Math.max(padL + 60, lastX),
      size.h - 5,
    );
  }, [columns, size, theme]);

  return (
    <div
      ref={wrapRef}
      className="chart-box"
      onMouseMove={(e) => {
        if (columns.length === 0) return;
        const rect = e.currentTarget.getBoundingClientRect();
        const { minPx, maxPx, plotH, colW } = boundsRef.current;
        const ci = Math.floor((e.clientX - rect.left - 8) / colW);
        const px = Math.round(maxPx - ((e.clientY - rect.top - 8) / plotH) * (maxPx - minPx));
        if (ci < 0 || ci >= columns.length || px < minPx || px > maxPx) {
          setHoverInfo('');
          return;
        }
        const col = columns[ci];
        const bq = col.bids.find(([p]) => p === px)?.[1] ?? 0;
        const aq = col.asks.find(([p]) => p === px)?.[1] ?? 0;
        setHoverInfo(
          `st=${col.cursor} · px ${formatPrice(px)} · bid ${formatQty(bq)} · ask ${formatQty(aq)}`,
        );
      }}
      onMouseLeave={() => setHoverInfo('')}
    >
      <canvas
        ref={canvasRef}
        className="heatmap-canvas"
        aria-label="Price-time liquidity heatmap"
      />
      {hoverInfo && <div className="chart-tooltip">{hoverInfo}</div>}
    </div>
  );
}
