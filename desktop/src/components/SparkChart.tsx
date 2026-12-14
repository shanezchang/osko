import React from 'react';

export interface SeriesConfig {
  label: string;
  values: (number | null | undefined)[];
  color: string;
  fill?: boolean;
}

interface SparkChartProps {
  series: SeriesConfig[];
  timestamps?: number[];
  height?: number;
  min?: number;
  max?: number;
  hoverIndex?: number | null;
  onHoverIndex?: (idx: number | null) => void;
  brushRange?: [number, number] | null;
  onBrushChange?: (range: [number, number] | null) => void;
  onInspect?: (idx: number) => void;
  cursorLabel?: string;
  maxGapSeconds?: number;
}

export const SparkChart: React.FC<SparkChartProps> = ({
  series,
  timestamps,
  height = 110,
  min = 0,
  max,
  hoverIndex = null,
  onHoverIndex,
  brushRange = null,
  onBrushChange,
  onInspect,
  cursorLabel,
  maxGapSeconds,
}) => {
  const draggingStart = React.useRef<number | null>(null);
  const dragged = React.useRef(false);
  const count = Math.max(0, ...series.map((s) => s.values.length));

  const computedMax = React.useMemo(() => {
    if (max != null) return max;
    let hi = min + 1;
    for (const s of series) {
      for (const v of s.values) {
        if (v != null && Number.isFinite(v) && v > hi) hi = v;
      }
    }
    return hi * 1.12;
  }, [series, min, max]);

  const hasValidTimestamps = Boolean(
    timestamps && timestamps.length === count && count >= 2 && timestamps[count - 1] > timestamps[0]
  );

  // Median step for gap detection (breaks line across sleep/outage gaps)
  const gapThresholdSec = React.useMemo(() => {
    if (!hasValidTimestamps || !timestamps) return Infinity;
    const diffs: number[] = [];
    for (let i = 1; i < timestamps.length; i++) {
      const d = timestamps[i] - timestamps[i - 1];
      if (d > 0) diffs.push(d);
    }
    if (diffs.length === 0) return Infinity;
    diffs.sort((a, b) => a - b);
    const median = diffs[Math.floor(diffs.length / 2)];
    return Math.max(median * 4, 30);
  }, [hasValidTimestamps, timestamps]);

  const width = 600;
  const padT = 8;
  const padB = 6;
  const innerH = height - padT - padB;
  const baseY = padT + innerH;

  const toX = (i: number) => {
    if (count <= 1) return 0;
    if (hasValidTimestamps && timestamps) {
      const t0 = timestamps[0];
      const span = Math.max(1, timestamps[count - 1] - t0);
      return ((timestamps[i] - t0) / span) * width;
    }
    return (i / (count - 1)) * width;
  };

  const toY = (v: number) => {
    const ratio = Math.max(0, Math.min(1, (v - min) / Math.max(1e-6, computedMax - min)));
    return padT + innerH * (1 - ratio);
  };

  const buildSegments = (vals: (number | null | undefined)[]) => {
    const segments: { x: number; y: number }[][] = [];
    let current: { x: number; y: number }[] = [];
    let lastValidIdx = -1;

    for (let i = 0; i < vals.length; i++) {
      const v = vals[i];
      if (v == null || !Number.isFinite(v)) {
        if (current.length > 0) {
          segments.push(current);
          current = [];
        }
        continue;
      }
      if (
        lastValidIdx >= 0 &&
        hasValidTimestamps &&
        timestamps &&
        timestamps[i] - timestamps[lastValidIdx] > (maxGapSeconds ?? gapThresholdSec)
      ) {
        if (current.length > 0) {
          segments.push(current);
          current = [];
        }
      }
      current.push({ x: toX(i), y: toY(v) });
      lastValidIdx = i;
    }
    if (current.length > 0) segments.push(current);

    return segments.map((pts) => {
      if (pts.length === 1) {
        const p = pts[0];
        return { line: `M ${p.x.toFixed(1)} ${p.y.toFixed(1)} l 1 0`, area: '' };
      }
      let line = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
      for (let i = 1; i < pts.length; i++) {
        const prev = pts[i - 1];
        const curr = pts[i];
        const cx = ((prev.x + curr.x) / 2).toFixed(1);
        line += ` C ${cx} ${prev.y.toFixed(1)}, ${cx} ${curr.y.toFixed(1)}, ${curr.x.toFixed(1)} ${curr.y.toFixed(1)}`;
      }
      const area = `${line} L ${pts[pts.length - 1].x.toFixed(1)} ${baseY.toFixed(1)} L ${pts[0].x.toFixed(1)} ${baseY.toFixed(1)} Z`;
      return { line, area };
    });
  };

  const clientXToIdx = (e: React.MouseEvent<SVGSVGElement>) => {
    if (count <= 1) return 0;
    const rect = e.currentTarget.getBoundingClientRect();
    const rel = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    if (hasValidTimestamps && timestamps) {
      const targetTs = timestamps[0] + rel * (timestamps[count - 1] - timestamps[0]);
      let best = 0;
      let bestDist = Infinity;
      for (let i = 0; i < count; i++) {
        const dist = Math.abs(timestamps[i] - targetTs);
        if (dist < bestDist) {
          bestDist = dist;
          best = i;
        }
      }
      return best;
    }
    return Math.round(rel * (count - 1));
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const idx = clientXToIdx(e);
    onHoverIndex?.(idx);
    if (draggingStart.current != null && onBrushChange) {
      const lo = Math.min(draggingStart.current, idx);
      const hi = Math.max(draggingStart.current, idx);
      if (hi !== lo) {
        dragged.current = true;
        onBrushChange([lo, hi]);
      } else if (dragged.current) {
        onBrushChange(null);
      }
    }
  };

  const handlePointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0 || !e.isPrimary || !(onBrushChange || onInspect)) return;
    const idx = clientXToIdx(e);
    dragged.current = false;
    draggingStart.current = idx;
    e.currentTarget.setPointerCapture(e.pointerId);
    onHoverIndex?.(idx);
  };

  const handlePointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    if (draggingStart.current == null || !e.isPrimary) return;
    if (!dragged.current) {
      if (onInspect) onInspect(clientXToIdx(e));
      else onBrushChange?.(null);
    }
    draggingStart.current = null;
  };

  if (count === 0) {
    return (
      <div
        className="flex items-center justify-center text-xs font-mono-num"
        style={{ height, color: 'var(--ink-muted)' }}
      >
        —
      </div>
    );
  }

  const position = Math.max(0, Math.min(hoverIndex ?? count - 1, count - 1));
  const interactive = !!onHoverIndex;
  const current = series.map((s) => `${s.label}: ${s.values[position]?.toFixed(2) ?? '—'}`).join(', ');
  return (
    <svg
      role={interactive ? 'slider' : 'img'}
      aria-label={interactive ? series.map((s) => s.label).join(', ') : current}
      tabIndex={interactive ? 0 : undefined}
      aria-valuemin={interactive ? 0 : undefined}
      aria-valuemax={interactive ? count - 1 : undefined}
      aria-valuenow={interactive ? position : undefined}
      aria-valuetext={interactive ? cursorLabel ?? current : undefined}
      onFocus={() => { if (interactive) onHoverIndex(position); }}
      onBlur={() => onHoverIndex?.(null)}
      onKeyDown={(e) => {
        if (!interactive) return;
        const target: Record<string, number> = { ArrowLeft: position - 1, ArrowRight: position + 1, Home: 0, End: count - 1 };
        if (e.key === 'Escape') { onBrushChange?.(null); onHoverIndex(null); return; }
        if (e.key === 'Enter' && onInspect) { e.preventDefault(); onInspect(position); return; }
        if (!Object.hasOwn(target, e.key)) return;
        e.preventDefault();
        const next = Math.min(count - 1, Math.max(0, target[e.key]));
        if (e.shiftKey && onBrushChange) {
          const anchor = brushRange ? (position === brushRange[0] ? brushRange[1] : brushRange[0]) : position;
          onBrushChange(anchor === next ? null : [Math.min(anchor, next), Math.max(anchor, next)]);
        }
        onHoverIndex(next);
      }}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className="w-full block cursor-crosshair select-none"
      style={{ height, touchAction: onBrushChange ? 'pan-y' : undefined }}
      onPointerMove={handlePointerMove}
      onPointerLeave={() => { if (draggingStart.current == null) onHoverIndex?.(null); }}
      onPointerDown={handlePointerDown}
      onPointerUp={handlePointerUp}
      onLostPointerCapture={() => { draggingStart.current = null; }}
    >
      {[0.25, 0.5, 0.75].map((frac) => {
        const y = padT + innerH * frac;
        return (
          <line
            key={frac}
            x1={0}
            y1={y}
            x2={width}
            y2={y}
            stroke="var(--rule)"
            strokeWidth="0.7"
            strokeDasharray="3 3"
          />
        );
      })}

      {brushRange && count > 1 && (
        <rect
          x={toX(brushRange[0])}
          y={0}
          width={Math.max(2, toX(brushRange[1]) - toX(brushRange[0]))}
          height={height}
          fill="var(--teal-soft)"
          stroke="var(--teal)"
          strokeWidth="0.8"
        />
      )}

      {series.map((s, si) => (
        <g key={si}>
          {buildSegments(s.values).map((seg, segIdx) => (
            <React.Fragment key={segIdx}>
              {series.length === 1 && s.fill !== false && seg.area && (
                <path d={seg.area} fill={s.color} fillOpacity="0.08" />
              )}
              {seg.line && (
                <path
                  d={seg.line}
                  fill="none"
                  stroke={s.color}
                  strokeWidth="2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeDasharray={si === 1 ? '5 3' : undefined}
                  vectorEffect="non-scaling-stroke"
                />
              )}
            </React.Fragment>
          ))}
        </g>
      ))}

      {hoverIndex != null && hoverIndex >= 0 && hoverIndex < count && (
        <line
          x1={toX(hoverIndex)}
          y1={0}
          x2={toX(hoverIndex)}
          y2={height}
          stroke="var(--vermilion)"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
      )}
    </svg>
  );
};
