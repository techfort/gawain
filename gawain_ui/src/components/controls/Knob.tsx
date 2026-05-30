/// SVG arc knob.
///
/// The indicator sweeps 270° clockwise from 7:30 (bottom-left) to 4:30
/// (bottom-right).  Drag vertically to change value; hold Shift for fine
/// control.  Double-click to reset.  Scroll wheel supported.
import React, { useCallback, useRef, useState } from 'react';

// ── Constants ─────────────────────────────────────────────────────────────────
const START_ANGLE  = -135; // degrees from 12 o'clock, clockwise
const TOTAL_ANGLE  = 270;  // degrees of total travel
const SENSITIVITY  = 0.004; // normalised value per pixel of vertical drag
const FINE_FACTOR  = 0.1;  // multiplier when Shift is held

// ── Geometry helpers ──────────────────────────────────────────────────────────

/** Convert an angle (degrees from 12 o'clock, clockwise) to SVG {x, y}. */
function polarToXY(deg: number, r: number, cx: number, cy: number) {
  const rad = (deg - 90) * Math.PI / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}

/** Build an SVG arc path string. */
function arcPath(startDeg: number, endDeg: number, r: number, cx: number, cy: number): string {
  if (Math.abs(endDeg - startDeg) < 0.01) return '';
  const s = polarToXY(startDeg, r, cx, cy);
  const e = polarToXY(endDeg,   r, cx, cy);
  const sweep = endDeg - startDeg;
  // Cap to just under 360° so the full-value arc still renders.
  const clampedSweep = Math.min(sweep, 359.99);
  const s2 = polarToXY(startDeg, r, cx, cy);
  const e2 = polarToXY(startDeg + clampedSweep, r, cx, cy);
  const large = clampedSweep > 180 ? 1 : 0;
  return `M ${s2.x.toFixed(2)} ${s2.y.toFixed(2)} A ${r} ${r} 0 ${large} 1 ${e2.x.toFixed(2)} ${e2.y.toFixed(2)}`;
}

// ── Component ─────────────────────────────────────────────────────────────────

interface KnobProps {
  paramId:      string;
  value:        number;       // normalised 0–1
  label?:       string;
  displayValue?: string;
  unit?:        string;
  color?:       string;
  size?:        'small' | 'medium' | 'large';
  stepped?:     number;       // discrete step count (0 = continuous)
  disabled?:    boolean;
  onBeginGesture?: (id: string) => void;
  onEndGesture?:   (id: string) => void;
  onChange:     (id: string, value: number) => void;
}

const SIZES = { small: 44, medium: 58, large: 76 } as const;

export const Knob: React.FC<KnobProps> = ({
  paramId, value, label, displayValue, unit,
  color = '#4ecdc4', size = 'medium', stepped,
  disabled = false, onBeginGesture, onEndGesture, onChange,
}) => {
  const sz   = SIZES[size];
  const cx   = sz / 2;
  const cy   = sz / 2;
  const arcR = sz * 0.375;
  const dotR = sz * 0.055;
  const bodyR = sz * 0.265;
  const swipeR = sz * 0.29;

  const drag = useRef<{ startY: number; startVal: number } | null>(null);
  const [hovered, setHovered] = useState(false);

  // Computed angles.
  const valueDeg  = START_ANGLE + value * TOTAL_ANGLE;
  const trackPath = arcPath(START_ANGLE, START_ANGLE + TOTAL_ANGLE, arcR, cx, cy);
  const fillPath  = value > 0.001 ? arcPath(START_ANGLE, valueDeg, arcR, cx, cy) : '';
  const dotPt     = polarToXY(valueDeg, swipeR, cx, cy);

  const snap = useCallback((v: number): number => {
    if (!stepped || stepped <= 1) return Math.max(0, Math.min(1, v));
    const s = Math.round(v * (stepped - 1)) / (stepped - 1);
    return Math.max(0, Math.min(1, s));
  }, [stepped]);

  const handlePointerDown = useCallback((e: React.PointerEvent) => {
    if (disabled) return;
    e.preventDefault();
    (e.target as Element).setPointerCapture(e.pointerId);
    drag.current = { startY: e.clientY, startVal: value };
    onBeginGesture?.(paramId);
  }, [disabled, value, paramId, onBeginGesture]);

  const handlePointerMove = useCallback((e: React.PointerEvent) => {
    if (!drag.current) return;
    const sens  = e.shiftKey ? SENSITIVITY * FINE_FACTOR : SENSITIVITY;
    const delta = (drag.current.startY - e.clientY) * sens;
    onChange(paramId, snap(drag.current.startVal + delta));
  }, [paramId, onChange, snap]);

  const handlePointerUp = useCallback(() => {
    if (!drag.current) return;
    drag.current = null;
    onEndGesture?.(paramId);
  }, [paramId, onEndGesture]);

  const handleDoubleClick = useCallback(() => {
    if (disabled) return;
    onBeginGesture?.(paramId);
    onChange(paramId, 0.5);
    onEndGesture?.(paramId);
  }, [disabled, paramId, onChange, onBeginGesture, onEndGesture]);

  const handleWheel = useCallback((e: React.WheelEvent) => {
    if (disabled) return;
    e.preventDefault();
    const step = e.shiftKey ? 0.005 : 0.02;
    onChange(paramId, snap(value + (e.deltaY < 0 ? step : -step)));
  }, [disabled, value, paramId, onChange, snap]);

  const strokeW = sz * 0.065;
  const opacity = disabled ? 0.35 : 1;

  return (
    <div
      style={{ display: 'inline-flex', flexDirection: 'column', alignItems: 'center',
               userSelect: 'none', opacity }}
      aria-label={label}
    >
      <svg
        width={sz} height={sz}
        viewBox={`0 0 ${sz} ${sz}`}
        style={{ cursor: disabled ? 'default' : 'ns-resize', display: 'block', touchAction: 'none' }}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onDoubleClick={handleDoubleClick}
        onWheel={handleWheel}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        role="slider"
        aria-valuenow={value}
        aria-valuemin={0}
        aria-valuemax={1}
      >
        {/* Track */}
        <path d={trackPath} fill="none" stroke="rgba(255,255,255,0.1)" strokeWidth={strokeW} strokeLinecap="round" />
        {/* Active fill */}
        {fillPath && (
          <path d={fillPath} fill="none" stroke={color} strokeWidth={strokeW} strokeLinecap="round"
                style={{ filter: hovered ? `drop-shadow(0 0 ${sz * 0.08}px ${color})` : 'none',
                         transition: 'filter 0.15s' }} />
        )}
        {/* Body shadow */}
        <circle cx={cx} cy={cy} r={bodyR + 2} fill="rgba(0,0,0,0.4)" />
        {/* Body */}
        <circle cx={cx} cy={cy} r={bodyR}
                fill="url(#knob-grad)" stroke="rgba(255,255,255,0.06)" strokeWidth="0.8" />
        {/* Indicator dot */}
        <circle cx={dotPt.x} cy={dotPt.y} r={dotR} fill={color} />
        {/* Gradient def */}
        <defs>
          <radialGradient id="knob-grad" cx="40%" cy="35%" r="65%">
            <stop offset="0%"   stopColor="rgba(60,60,80,0.98)" />
            <stop offset="100%" stopColor="rgba(18,18,26,0.99)" />
          </radialGradient>
        </defs>
      </svg>

      {/* Value readout */}
      {displayValue !== undefined && (
        <span style={{ fontSize: sz * 0.21, color: 'rgba(200,220,240,0.65)', marginTop: 2, letterSpacing: '0.02em' }}>
          {displayValue}{unit ? ' ' + unit : ''}
        </span>
      )}

      {/* Label */}
      {label && (
        <span style={{ fontSize: sz * 0.21, color: 'rgba(170,190,210,0.5)', marginTop: 1, textTransform: 'uppercase', letterSpacing: '0.05em' }}>
          {label}
        </span>
      )}
    </div>
  );
};
