import React, { useId } from 'react';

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
  unit?: string;
}

export const SparkChart: React.FC<SparkChartProps> = ({
  series,
  height = 110,
  min = 0,
  max,
  hoverIndex = null,
  onHoverIndex,
  brushRange = null,
  onBrushChange,
}) => {
  const uid = useId();
  const [draggingStart, setDraggingStart] = React.useState<number | null>(null);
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

  const width = 600;
  const padT = 8;
  const padB = 6;
  const innerH = height - padT - padB;

  const toX = (i: number) => (count <= 1 ? 0 : (i / (count - 1)) * width);
  const toY = (v: number) => {
    const ratio = Math.max(0, Math.min(1, (v - min) / Math.max(1e-6, computedMax - min)));
    return padT + innerH * (1 - ratio);
  };

  const buildPath = (vals: (number | null | undefined)[]) => {
    const pts: { x: number; y: number }[] = [];
    for (let i = 0; i < vals.length; i++) {
      const v = vals[i];
      if (v != null && Number.isFinite(v)) {
        pts.push({ x: toX(i), y: toY(v) });
      }
    }
    if (pts.length === 0) return { line: '', area: '' };
    if (pts.length === 1) {
      const p = pts[0];
      return { line: `M ${p.x} ${p.y} L ${width} ${p.y}`, area: '' };
    }
    let line = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
    for (let i = 1; i < pts.length; i++) {
      const prev = pts[i - 1];
      const curr = pts[i];
      const cx = ((prev.x + curr.x) / 2).toFixed(1);
      line += ` C ${cx} ${prev.y.toFixed(1)}, ${cx} ${curr.y.toFixed(1)}, ${curr.x.toFixed(1)} ${curr.y.toFixed(1)}`;
    }
    const baseY = (padT + innerH).toFixed(1);
    const area = `${line} L ${pts[pts.length - 1].x.toFixed(1)} ${baseY} L ${pts[0].x.toFixed(1)} ${baseY} Z`;
    return { line, area };
  };

  const clientXToIdx = (e: React.MouseEvent<SVGSVGElement>) => {
    if (count <= 1) return 0;
    const rect = e.currentTarget.getBoundingClientRect();
    const rel = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    return Math.round(rel * (count - 1));
  };

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const idx = clientXToIdx(e);
    onHoverIndex?.(idx);
    if (draggingStart != null && onBrushChange) {
      const lo = Math.min(draggingStart, idx);
      const hi = Math.max(draggingStart, idx);
      if (hi - lo >= 2) onBrushChange([lo, hi]);
    }
  };

  const handleMouseDown = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!onBrushChange || count < 3) return;
    const idx = clientXToIdx(e);
    setDraggingStart(idx);
    onBrushChange(null);
  };

  const handleMouseUp = () => {
    setDraggingStart(null);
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

  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className="w-full block cursor-crosshair select-none"
      style={{ height }}
      onMouseMove={handleMouseMove}
      onMouseLeave={() => {
        setDraggingStart(null);
        onHoverIndex?.(null);
      }}
      onMouseDown={handleMouseDown}
      onMouseUp={handleMouseUp}
    >
      <defs>
        {series.map((s, si) => (
          <linearGradient key={si} id={`${uid}-g-${si}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={s.color} stopOpacity="0.22" />
            <stop offset="100%" stopColor={s.color} stopOpacity="0.01" />
          </linearGradient>
        ))}
      </defs>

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

      {series.map((s, si) => {
        const { line, area } = buildPath(s.values);
        return (
          <g key={si}>
            {s.fill !== false && area && (
              <path d={area} fill={`url(#${uid}-g-${si})`} />
            )}
            {line && (
              <path
                d={line}
                fill="none"
                stroke={s.color}
                strokeWidth="1.75"
                vectorEffect="non-scaling-stroke"
              />
            )}
          </g>
        );
      })}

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
