/// Analog-style arc gauge with segmented zones and optional needle.
import React from 'react';

interface AnalogGaugeProps {
  value:    number;   // normalised 0–1
  label?:   string;
  color?:   string;
  style?:   'arc' | 'needle' | 'bar';
  segments?: number;
  size?:    number;
}

const START_DEG = -135;
const TOTAL_DEG =  270;

function polarToXY(deg: number, r: number, cx: number, cy: number) {
  const rad = (deg - 90) * Math.PI / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}

function arcPath(s: number, e: number, r: number, cx: number, cy: number) {
  const p1   = polarToXY(s, r, cx, cy);
  const p2   = polarToXY(e, r, cx, cy);
  const large = (e - s) > 180 ? 1 : 0;
  return `M ${p1.x.toFixed(2)} ${p1.y.toFixed(2)} A ${r} ${r} 0 ${large} 1 ${p2.x.toFixed(2)} ${p2.y.toFixed(2)}`;
}

export const AnalogGauge: React.FC<AnalogGaugeProps> = ({
  value, label, color = '#4ecdc4', style = 'arc', segments = 10, size = 80,
}) => {
  const cx  = size / 2;
  const cy  = size / 2;
  const r   = size * 0.38;
  const valueDeg = START_DEG + value * TOTAL_DEG;

  if (style === 'needle') {
    const needleLen  = r * 0.85;
    const np = polarToXY(valueDeg, needleLen, cx, cy);
    const pivot = polarToXY(valueDeg, 5, cx, cy);

    return (
      <div style={{ display: 'inline-flex', flexDirection: 'column', alignItems: 'center', gap: 3 }}>
        <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
          {/* Track */}
          <path d={arcPath(START_DEG, START_DEG + TOTAL_DEG, r, cx, cy)}
                fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth={size * 0.07} strokeLinecap="round" />

          {/* Zone coloring: green→yellow→red */}
          <path d={arcPath(START_DEG, START_DEG + TOTAL_DEG * 0.6, r, cx, cy)}
                fill="none" stroke={`${color}44`} strokeWidth={size * 0.07} strokeLinecap="round" />
          <path d={arcPath(START_DEG + TOTAL_DEG * 0.6, START_DEG + TOTAL_DEG * 0.85, r, cx, cy)}
                fill="none" stroke="#f5a62344" strokeWidth={size * 0.07} strokeLinecap="round" />
          <path d={arcPath(START_DEG + TOTAL_DEG * 0.85, START_DEG + TOTAL_DEG, r, cx, cy)}
                fill="none" stroke="#e9456044" strokeWidth={size * 0.07} strokeLinecap="round" />

          {/* Segment ticks */}
          {Array.from({ length: segments + 1 }, (_, i) => {
            const deg  = START_DEG + (i / segments) * TOTAL_DEG;
            const p1   = polarToXY(deg, r * 0.82, cx, cy);
            const p2   = polarToXY(deg, r * 0.72, cx, cy);
            return <line key={i} x1={p1.x} y1={p1.y} x2={p2.x} y2={p2.y}
                         stroke="rgba(255,255,255,0.3)" strokeWidth={1} />;
          })}

          {/* Needle */}
          <line x1={cx} y1={cy} x2={np.x} y2={np.y}
                stroke={color} strokeWidth={1.5} strokeLinecap="round" />
          {/* Pivot */}
          <circle cx={cx} cy={cy} r={4} fill={color} />
        </svg>
        {label && <span style={{ fontSize: 9, color: 'rgba(170,190,210,0.5)', textTransform: 'uppercase', letterSpacing: '0.05em' }}>{label}</span>}
      </div>
    );
  }

  // Default: arc style
  return (
    <div style={{ display: 'inline-flex', flexDirection: 'column', alignItems: 'center', gap: 3 }}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
        <path d={arcPath(START_DEG, START_DEG + TOTAL_DEG, r, cx, cy)}
              fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth={size * 0.07} strokeLinecap="round" />
        {value > 0.001 && (
          <path d={arcPath(START_DEG, valueDeg, r, cx, cy)}
                fill="none" stroke={color} strokeWidth={size * 0.07} strokeLinecap="round"
                style={{ filter: `drop-shadow(0 0 ${size * 0.04}px ${color})` }} />
        )}
        {/* Segment ticks */}
        {Array.from({ length: segments + 1 }, (_, i) => {
          const deg  = START_DEG + (i / segments) * TOTAL_DEG;
          const p1   = polarToXY(deg, r * 1.04, cx, cy);
          const p2   = polarToXY(deg, r * 1.18, cx, cy);
          return <line key={i} x1={p1.x} y1={p1.y} x2={p2.x} y2={p2.y}
                       stroke="rgba(255,255,255,0.25)" strokeWidth={1} />;
        })}
        {/* Center value text */}
        <text x={cx} y={cy + 5} textAnchor="middle" fill={color}
              fontSize={size * 0.18} fontFamily="system-ui" fontWeight="600">
          {Math.round(value * 100)}
        </text>
      </svg>
      {label && <span style={{ fontSize: 9, color: 'rgba(170,190,210,0.5)', textTransform: 'uppercase', letterSpacing: '0.05em' }}>{label}</span>}
    </div>
  );
};
