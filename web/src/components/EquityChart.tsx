import { useEffect, useRef, useState } from 'react';
import { formatSigned } from '../utils/format';

interface EquityChartProps {
  values: number[];
  label: string;
  decimals?: number;
  anchorZero?: boolean;
  minSpan?: number;
  fixedMin?: number;
  fixedMax?: number;
  forceColor?: 'up' | 'down' | 'neutral';
  unitSuffix?: string;
}

export function EquityChart({
  values,
  label,
  decimals = 0,
  anchorZero = true,
  minSpan = 20,
  fixedMin,
  fixedMax,
  forceColor,
  unitSuffix = '',
}: EquityChartProps) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 480, h: 160 });
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => {
      const rect = el.getBoundingClientRect();
      setSize({
        w: Math.max(180, Math.round(rect.width)),
        h: Math.max(96, Math.round(rect.height)),
      });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  if (values.length < 2) {
    return (
      <div ref={wrapRef} className="chart-box" style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-2)', fontSize: 11 }}>
        Awaiting {label.toLowerCase()} samples — press START or STEP
      </div>
    );
  }

  const padL = 10;
  const padR = 68;
  const padT = 14;
  const padB = 20;
  const plotW = Math.max(40, size.w - padL - padR);
  const plotH = Math.max(40, size.h - padT - padB);

  let rawMin = Math.min(...values);
  let rawMax = Math.max(...values);
  if (anchorZero) {
    rawMin = Math.min(0, rawMin);
    rawMax = Math.max(0, rawMax);
  }
  if (fixedMin !== undefined) rawMin = Math.min(rawMin, fixedMin);
  if (fixedMax !== undefined) rawMax = Math.max(rawMax, fixedMax);

  const curSpan = rawMax - rawMin;
  let minV = rawMin;
  let maxV = rawMax;
  if (curSpan < minSpan) {
    const mid = anchorZero && Math.abs(rawMax + rawMin) < minSpan * 0.5 ? 0 : (rawMax + rawMin) * 0.5;
    minV = mid - minSpan * 0.5;
    maxV = mid + minSpan * 0.5;
  } else {
    const pad = curSpan * 0.08;
    minV = fixedMin !== undefined && rawMin <= fixedMin ? fixedMin : rawMin - pad;
    maxV = fixedMax !== undefined && rawMax >= fixedMax ? fixedMax : rawMax + pad;
  }
  const span = Math.max(maxV - minV, 1e-6);

  const xOf = (i: number) => padL + (i / (values.length - 1)) * plotW;
  const yOf = (v: number) => padT + (1 - (v - minV) / span) * plotH;

  const pts = values.map((v, i) => `${xOf(i).toFixed(1)},${yOf(v).toFixed(1)}`).join(' ');
  const last = values[values.length - 1];
  const color =
    forceColor === 'up'
      ? 'var(--up)'
      : forceColor === 'down'
        ? 'var(--down)'
        : forceColor === 'neutral'
          ? 'var(--text-0)'
          : last >= 0
            ? 'var(--up)'
            : 'var(--down)';

  const zeroInRange = minV <= 0 && maxV >= 0;
  const zeroY = yOf(0);
  const ticks = [maxV, (maxV + minV) * 0.5, minV];
  const fmtVal = (v: number) =>
    anchorZero ? `${formatSigned(v, decimals)}${unitSuffix}` : `${v.toFixed(decimals)}${unitSuffix}`;

  const hVal = hoverIdx !== null ? values[hoverIdx] : null;
  const hX = hoverIdx !== null ? xOf(hoverIdx) : 0;
  const hY = hoverIdx !== null && hVal !== null ? yOf(hVal) : 0;

  return (
    <div
      ref={wrapRef}
      className="chart-box"
      onMouseMove={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        const relX = e.clientX - rect.left - padL;
        const frac = Math.max(0, Math.min(1, relX / plotW));
        setHoverIdx(Math.round(frac * (values.length - 1)));
      }}
      onMouseLeave={() => setHoverIdx(null)}
    >
      <svg
        width={size.w}
        height={size.h}
        viewBox={`0 0 ${size.w} ${size.h}`}
        role="img"
        aria-label={label}
        style={{ display: 'block' }}
      >
        {ticks.map((t, i) => {
          const y = yOf(t);
          return (
            <g key={i}>
              <line
                x1={padL}
                y1={y}
                x2={padL + plotW}
                y2={y}
                stroke="var(--line)"
                strokeWidth="1"
              />
              <text
                x={padL + plotW + 6}
                y={y + 3}
                fill="var(--text-1)"
                fontSize="10"
                fontFamily="var(--font-mono)"
              >
                {fmtVal(t)}
              </text>
            </g>
          );
        })}

        {zeroInRange && (
          <line
            x1={padL}
            y1={zeroY}
            x2={padL + plotW}
            y2={zeroY}
            stroke="var(--line-strong)"
            strokeWidth="1"
            strokeDasharray="3 3"
          />
        )}

        <line
          x1={padL + plotW}
          y1={padT}
          x2={padL + plotW}
          y2={padT + plotH}
          stroke="var(--line-strong)"
          strokeWidth="1"
        />

        <polyline fill="none" stroke={color} strokeWidth="1.5" points={pts} />

        <text x={padL} y={size.h - 5} fill="var(--text-2)" fontSize="9" fontFamily="var(--font-mono)">
          t=0
        </text>
        <text
          x={padL + plotW}
          y={size.h - 5}
          textAnchor="end"
          fill="var(--text-2)"
          fontSize="9"
          fontFamily="var(--font-mono)"
        >
          n={values.length}
        </text>

        {hoverIdx !== null && hVal !== null && (
          <g>
            <line
              x1={hX}
              y1={padT}
              x2={hX}
              y2={padT + plotH}
              stroke="var(--line-strong)"
              strokeWidth="1"
            />
            <circle cx={hX} cy={hY} r="3" fill={color} stroke="var(--bg-0)" strokeWidth="1" />
          </g>
        )}
      </svg>
      {hoverIdx !== null && hVal !== null && (
        <div className="chart-tooltip">
          #{hoverIdx + 1} · {fmtVal(hVal)}
        </div>
      )}
    </div>
  );
}
