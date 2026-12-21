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
  const boundsRef = useRef<{ minPx: number; maxPx: number; plotW: number; plotH: number }>({
    minPx: 9980,
    maxPx: 10020,
    plotW: 400,
    plotH: 130,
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
    const bg = styles.getPropertyValue('--bg-0').trim() || '#090b0d';
    const line = styles.getPropertyValue('--line').trim() || '#202730';
    const text1 = styles.getPropertyValue('--text-1').trim() || '#8c97a3';
    const text2 = styles.getPropertyValue('--text-2').trim() || '#5b6570';
    const upRgb = styles.getPropertyValue('--up-rgb').trim() || '0, 196, 106';
    const downRgb = styles.getPropertyValue('--down-rgb').trim() || '240, 72, 72';
    const midColor = styles.getPropertyValue('--mid-line').trim() || '#e3e7eb';

    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, size.w, size.h);

    const padL = 8;
    const padR = 54;
    const padT = 8;
    const padB = 18;
    const plotW = Math.max(40, size.w - padL - padR);
    const plotH = Math.max(40, size.h - padT - padB);

    if (columns.length === 0) {
      ctx.fillStyle = text2;
      ctx.font = '11px "IBM Plex Mono", monospace';
      ctx.textAlign = 'center';
      ctx.fillText('Awaiting order-book snapshots', padL + plotW / 2, padT + plotH / 2);
      return;
    }

    const latestMid = Math.round(columns[columns.length - 1].mid);
    let minPx = latestMid - 18;
    let maxPx = latestMid + 18;
    let maxQty = 10;
    for (const col of columns) {
      const m = Math.round(col.mid);
      if (m - 12 < minPx) minPx = m - 12;
      if (m + 12 > maxPx) maxPx = m + 12;
      for (const [, q] of col.bids) if (q > maxQty) maxQty = q;
      for (const [, q] of col.asks) if (q > maxQty) maxQty = q;
    }
    const spanPx = Math.max(12, Math.min(60, maxPx - minPx));
    const center = Math.round((maxPx + minPx) * 0.5);
    minPx = center - Math.floor(spanPx / 2);
    maxPx = minPx + spanPx;
    boundsRef.current = { minPx, maxPx, plotW, plotH };

    const rows = maxPx - minPx + 1;
    const rowH = plotH / rows;
    const maxSlots = Math.max(columns.length, 48);
    const colW = plotW / maxSlots;
    const startColOffset = maxSlots - columns.length;

    // Subtle horizontal price gridlines
    ctx.strokeStyle = line;
    ctx.lineWidth = 1;
    const labelStep = Math.max(4, Math.round(rows / 4));
    ctx.font = '10px "IBM Plex Mono", monospace';
    ctx.fillStyle = text1;
    ctx.textAlign = 'left';
    for (let px = minPx; px <= maxPx; px += labelStep) {
      const y = padT + (maxPx - px) * rowH + rowH * 0.5;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(padL + plotW, y);
      ctx.stroke();
      ctx.fillText(formatPrice(px), padL + plotW + 5, y + 3);
    }

    // Draw flat quantized liquidity cells
    for (let ci = 0; ci < columns.length; ci++) {
      const col = columns[ci];
      const x = padL + (startColOffset + ci) * colW;
      for (const [px, qty] of col.bids) {
        if (px < minPx || px > maxPx) continue;
        const alpha = Math.min(0.88, 0.14 + 0.74 * Math.sqrt(qty / maxQty));
        const y = padT + (maxPx - px) * rowH;
        ctx.fillStyle = `rgba(${upRgb}, ${alpha.toFixed(2)})`;
        ctx.fillRect(x, y, Math.ceil(colW), Math.max(1, Math.ceil(rowH)));
      }
      for (const [px, qty] of col.asks) {
        if (px < minPx || px > maxPx) continue;
        const alpha = Math.min(0.88, 0.14 + 0.74 * Math.sqrt(qty / maxQty));
        const y = padT + (maxPx - px) * rowH;
        ctx.fillStyle = `rgba(${downRgb}, ${alpha.toFixed(2)})`;
        ctx.fillRect(x, y, Math.ceil(colW), Math.max(1, Math.ceil(rowH)));
      }
    }

    // Mid-price trajectory overlay
    ctx.strokeStyle = midColor;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    for (let ci = 0; ci < columns.length; ci++) {
      const col = columns[ci];
      const x = padL + (startColOffset + ci + 0.5) * colW;
      const clampedMid = Math.max(minPx, Math.min(maxPx, col.mid));
      const y = padT + (maxPx - clampedMid + 0.5) * rowH;
      if (ci === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();

    // Right border spine & time labels
    ctx.strokeStyle = line;
    ctx.beginPath();
    ctx.moveTo(padL + plotW, padT);
    ctx.lineTo(padL + plotW, padT + plotH);
    ctx.stroke();

    ctx.fillStyle = text2;
    ctx.font = '9px "IBM Plex Mono", monospace';
    ctx.textAlign = 'left';
    ctx.fillText(`c=${columns[0].cursor}`, padL, size.h - 5);
    ctx.textAlign = 'right';
    ctx.fillText(
      `c=${columns[columns.length - 1].cursor} · ${columns.length} frames`,
      padL + plotW,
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
        const { minPx, maxPx, plotW, plotH } = boundsRef.current;
        const maxSlots = Math.max(columns.length, 48);
        const startOff = maxSlots - columns.length;
        const slot = Math.floor(((e.clientX - rect.left - 8) / plotW) * maxSlots);
        const ci = slot - startOff;
        const px = Math.round(maxPx - ((e.clientY - rect.top - 8) / plotH) * (maxPx - minPx));
        if (ci < 0 || ci >= columns.length || px < minPx || px > maxPx) {
          setHoverInfo('');
          return;
        }
        const col = columns[ci];
        const bq = col.bids.find(([p]) => p === px)?.[1] ?? 0;
        const aq = col.asks.find(([p]) => p === px)?.[1] ?? 0;
        setHoverInfo(
          `c=${col.cursor} · px ${formatPrice(px)} · bid ${formatQty(bq)} · ask ${formatQty(aq)}`,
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
