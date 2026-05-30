import React, { useCallback, useRef } from 'react';

interface SliderProps {
  paramId:      string;
  value:        number;
  label?:       string;
  displayValue?: string;
  unit?:        string;
  color?:       string;
  orientation?: 'horizontal' | 'vertical';
  length?:      number;
  disabled?:    boolean;
  onBeginGesture?: (id: string) => void;
  onEndGesture?:   (id: string) => void;
  onChange:     (id: string, value: number) => void;
}

const THICKNESS = 6;
const THUMB_R   = 9;

export const Slider: React.FC<SliderProps> = ({
  paramId, value, label, displayValue, unit,
  color = '#4ecdc4', orientation = 'vertical', length = 120,
  disabled = false, onBeginGesture, onEndGesture, onChange,
}) => {
  const isH  = orientation === 'horizontal';
  const W    = isH ? length : THICKNESS * 2 + THUMB_R * 2;
  const H    = isH ? THICKNESS * 2 + THUMB_R * 2 : length;
  const drag = useRef<{ startPos: number; startVal: number } | null>(null);
  const trackRef = useRef<SVGLineElement>(null);

  const trackLen = length - THUMB_R * 2;
  const thumbPos = isH
    ? THUMB_R + value * trackLen
    : H - THUMB_R - value * trackLen;

  // Track endpoints.
  const cx = W / 2;
  const cy = H / 2;
  const tx1 = isH ? THUMB_R   : cx;
  const ty1 = isH ? cy         : THUMB_R;
  const tx2 = isH ? W - THUMB_R : cx;
  const ty2 = isH ? cy          : H - THUMB_R;

  const getNewValue = useCallback((e: React.PointerEvent | PointerEvent) => {
    if (!drag.current) return null;
    const rect = (trackRef.current as Element | null)?.closest('svg')?.getBoundingClientRect();
    if (!rect) return null;
    if (isH) {
      const x    = e.clientX - rect.left;
      const norm = (x - THUMB_R) / trackLen;
      return Math.max(0, Math.min(1, norm));
    } else {
      const y    = e.clientY - rect.top;
      const norm = 1 - (y - THUMB_R) / trackLen;
      return Math.max(0, Math.min(1, norm));
    }
  }, [isH, trackLen]);

  const handlePointerDown = useCallback((e: React.PointerEvent) => {
    if (disabled) return;
    e.preventDefault();
    (e.target as Element).setPointerCapture(e.pointerId);
    drag.current = { startPos: isH ? e.clientX : e.clientY, startVal: value };
    onBeginGesture?.(paramId);

    // Jump to click position immediately.
    const v = getNewValue(e);
    if (v !== null) onChange(paramId, v);
  }, [disabled, isH, value, paramId, onBeginGesture, onChange, getNewValue]);

  const handlePointerMove = useCallback((e: React.PointerEvent) => {
    if (!drag.current) return;
    const v = getNewValue(e);
    if (v !== null) onChange(paramId, v);
  }, [paramId, onChange, getNewValue]);

  const handlePointerUp = useCallback(() => {
    if (!drag.current) return;
    drag.current = null;
    onEndGesture?.(paramId);
  }, [paramId, onEndGesture]);

  const handleWheel = useCallback((e: React.WheelEvent) => {
    if (disabled) return;
    e.preventDefault();
    const step = e.shiftKey ? 0.005 : 0.02;
    onChange(paramId, Math.max(0, Math.min(1, value + (e.deltaY < 0 ? step : -step))));
  }, [disabled, value, paramId, onChange]);

  // Active fill endpoints.
  const fillX1 = isH ? THUMB_R         : cx - THICKNESS * 0.4;
  const fillY1 = isH ? cy - THICKNESS * 0.4 : thumbPos;
  const fillX2 = isH ? thumbPos         : cx + THICKNESS * 0.4;
  const fillY2 = isH ? cy + THICKNESS * 0.4 : H - THUMB_R;

  return (
    <div style={{ display: 'inline-flex', flexDirection: isH ? 'row' : 'column',
                  alignItems: 'center', gap: 6, userSelect: 'none',
                  opacity: disabled ? 0.35 : 1 }}>
      {label && (
        <span style={{ fontSize: 10, color: 'rgba(170,190,210,0.5)',
                       textTransform: 'uppercase', letterSpacing: '0.05em',
                       writingMode: isH ? 'horizontal-tb' : 'vertical-lr' }}>
          {label}
        </span>
      )}

      <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`}
           style={{ cursor: disabled ? 'default' : isH ? 'ew-resize' : 'ns-resize', touchAction: 'none' }}
           onPointerDown={handlePointerDown}
           onPointerMove={handlePointerMove}
           onPointerUp={handlePointerUp}
           onWheel={handleWheel}
      >
        {/* Track background */}
        <line ref={trackRef}
              x1={tx1} y1={ty1} x2={tx2} y2={ty2}
              stroke="rgba(255,255,255,0.1)" strokeWidth={THICKNESS} strokeLinecap="round" />
        {/* Active fill */}
        <line x1={fillX1} y1={fillY1} x2={fillX2} y2={fillY2}
              stroke={color} strokeWidth={THICKNESS} strokeLinecap="round" />
        {/* Thumb */}
        <circle
          cx={isH ? thumbPos : cx}
          cy={isH ? cy : thumbPos}
          r={THUMB_R}
          fill="#1e1e2e" stroke={color} strokeWidth={1.5}
        />
      </svg>

      {displayValue !== undefined && (
        <span style={{ fontSize: 10, color: 'rgba(200,220,240,0.65)', minWidth: 32, textAlign: 'center' }}>
          {displayValue}{unit ? ' ' + unit : ''}
        </span>
      )}
    </div>
  );
};
