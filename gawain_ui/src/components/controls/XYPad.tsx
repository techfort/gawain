/// 2D pad that controls two parameters simultaneously.
import React, { useCallback, useRef } from 'react';

interface XYPadProps {
  paramIdX:    string;
  paramIdY:    string;
  valueX:      number;   // normalised 0–1
  valueY:      number;
  labelX?:     string;
  labelY?:     string;
  color?:      string;
  size?:       number;
  disabled?:   boolean;
  onBeginGesture?: (id: string) => void;
  onEndGesture?:   (id: string) => void;
  onChange:    (idX: string, vX: number, idY: string, vY: number) => void;
}

const PAD_PAD = 14; // padding inside the border

export const XYPad: React.FC<XYPadProps> = ({
  paramIdX, paramIdY, valueX, valueY,
  labelX, labelY, color = '#4ecdc4', size = 140,
  disabled = false, onBeginGesture, onEndGesture, onChange,
}) => {
  const isDragging = useRef(false);
  const svgRef     = useRef<SVGSVGElement>(null);

  const inner = size - PAD_PAD * 2;

  // Crosshair position.
  const dotX = PAD_PAD + valueX * inner;
  const dotY = PAD_PAD + (1 - valueY) * inner;

  const xyFromEvent = useCallback((e: PointerEvent | React.PointerEvent) => {
    const rect = svgRef.current!.getBoundingClientRect();
    const x = Math.max(0, Math.min(1, (e.clientX - rect.left - PAD_PAD) / inner));
    const y = Math.max(0, Math.min(1, 1 - (e.clientY - rect.top - PAD_PAD) / inner));
    return { x, y };
  }, [inner]);

  const handlePointerDown = useCallback((e: React.PointerEvent) => {
    if (disabled) return;
    e.preventDefault();
    (e.target as Element).setPointerCapture(e.pointerId);
    isDragging.current = true;
    onBeginGesture?.(paramIdX);
    onBeginGesture?.(paramIdY);
    const { x, y } = xyFromEvent(e);
    onChange(paramIdX, x, paramIdY, y);
  }, [disabled, paramIdX, paramIdY, onBeginGesture, onChange, xyFromEvent]);

  const handlePointerMove = useCallback((e: React.PointerEvent) => {
    if (!isDragging.current) return;
    const { x, y } = xyFromEvent(e);
    onChange(paramIdX, x, paramIdY, y);
  }, [paramIdX, paramIdY, onChange, xyFromEvent]);

  const handlePointerUp = useCallback(() => {
    if (!isDragging.current) return;
    isDragging.current = false;
    onEndGesture?.(paramIdX);
    onEndGesture?.(paramIdY);
  }, [paramIdX, paramIdY, onEndGesture]);

  return (
    <div style={{ display: 'inline-flex', flexDirection: 'column', alignItems: 'center',
                  userSelect: 'none', opacity: disabled ? 0.35 : 1 }}>
      <svg
        ref={svgRef}
        width={size} height={size}
        viewBox={`0 0 ${size} ${size}`}
        style={{ cursor: disabled ? 'default' : 'crosshair', display: 'block', touchAction: 'none' }}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
      >
        {/* Border */}
        <rect x={1} y={1} width={size - 2} height={size - 2}
              rx={6} fill="rgba(0,0,0,0.3)" stroke="rgba(255,255,255,0.1)" strokeWidth={1} />

        {/* Grid lines */}
        <line x1={PAD_PAD} y1={size / 2} x2={size - PAD_PAD} y2={size / 2}
              stroke="rgba(255,255,255,0.05)" strokeWidth={1} />
        <line x1={size / 2} y1={PAD_PAD} x2={size / 2} y2={size - PAD_PAD}
              stroke="rgba(255,255,255,0.05)" strokeWidth={1} />

        {/* Cross-hair lines */}
        <line x1={dotX} y1={PAD_PAD} x2={dotX} y2={size - PAD_PAD}
              stroke={color + '55'} strokeWidth={1} />
        <line x1={PAD_PAD} y1={dotY} x2={size - PAD_PAD} y2={dotY}
              stroke={color + '55'} strokeWidth={1} />

        {/* Dot */}
        <circle cx={dotX} cy={dotY} r={8}
                fill={color + '33'} stroke={color} strokeWidth={1.5}
                style={{ filter: `drop-shadow(0 0 5px ${color})` }} />
        <circle cx={dotX} cy={dotY} r={3} fill={color} />

        {/* Axis labels */}
        {labelX && (
          <text x={size - PAD_PAD} y={size - 4} textAnchor="end"
                fill="rgba(170,190,210,0.35)" fontSize={9} fontFamily="system-ui"
                style={{ textTransform: 'uppercase' }}>
            {labelX}
          </text>
        )}
        {labelY && (
          <text x={4} y={PAD_PAD} textAnchor="start"
                fill="rgba(170,190,210,0.35)" fontSize={9} fontFamily="system-ui"
                style={{ textTransform: 'uppercase' }}>
            {labelY}
          </text>
        )}
      </svg>
    </div>
  );
};
