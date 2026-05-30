/// 7-segment style LED / LCD numeric display.
import React from 'react';

interface DigitDisplayProps {
  value:    number;    // raw value to display
  label?:   string;
  unit?:    string;
  digits?:  number;
  decimal?: number;
  style?:   'led' | 'lcd' | 'plain';
  width?:   number;
}

// 7-segment encoding: segments a b c d e f g
// Bit positions: a=6 b=5 c=4 d=3 e=2 f=1 g=0
const SEGMENTS: Record<string, number> = {
  '0': 0b1111110, '1': 0b0110000, '2': 0b1101101, '3': 0b1111001,
  '4': 0b0110011, '5': 0b1011011, '6': 0b1011111, '7': 0b1110000,
  '8': 0b1111111, '9': 0b1111011, '-': 0b0000001, ' ': 0b0000000,
};

// SVG path for each segment (in a 14×24 cell).
const SEG_PATHS: string[] = [
  'M 2 1 L 12 1 L 11 3 L 3 3 Z',      // a – top
  'M 12 2 L 14 4 L 13 12 L 11 11 Z',  // b – top-right
  'M 12 14 L 14 16 L 13 23 L 11 22 Z',// c – bottom-right
  'M 2 23 L 12 23 L 11 21 L 3 21 Z',  // d – bottom
  'M 0 16 L 2 14 L 3 22 L 1 23 Z',    // e – bottom-left
  'M 0 4 L 2 2 L 3 11 L 1 12 Z',      // f – top-left
  'M 2 12 L 3 11 L 11 11 L 12 12 L 11 13 L 3 13 Z', // g – middle
];

const CELL_W = 14;
const CELL_H = 24;
const CELL_GAP = 2;
const DOT_W = 5;

function SevenSegDigit({ ch, on, off }: { ch: string; on: string; off: string }) {
  const enc = SEGMENTS[ch] ?? 0b0000000;
  return (
    <g>
      {SEG_PATHS.map((d, i) => (
        <path key={i} d={d} fill={enc & (1 << (6 - i)) ? on : off} />
      ))}
    </g>
  );
}

export const DigitDisplay: React.FC<DigitDisplayProps> = ({
  value, label, unit, digits = 4, decimal = 1,
  style = 'led', width,
}) => {
  const formatted = value.toFixed(decimal);
  // Pad to fill digit count (add space for negative sign slot).
  const raw   = formatted.replace('.', '');
  const chars = formatted.split('').filter(c => c !== '.');

  // Determine total SVG width.
  const decimalDots = (formatted.match(/\./g) || []).length;
  const charCount   = chars.length;
  const totalW      = charCount * (CELL_W + CELL_GAP) + decimalDots * (DOT_W + CELL_GAP) + 8;
  const totalH      = CELL_H + 8;

  const bg  = style === 'led' ? '#0a0a0a' : style === 'lcd' ? '#1a2a1a' : 'transparent';
  const on  = style === 'led' ? '#ff3c00' : style === 'lcd' ? '#3a9f3a' : '#c8e0ff';
  const off = style === 'led' ? '#1a0800' : style === 'lcd' ? '#0f1f0f' : 'rgba(200,224,255,0.08)';

  let curX = 4;
  const elements: React.ReactNode[] = [];
  for (const ch of formatted.split('')) {
    if (ch === '.') {
      // Decimal point.
      elements.push(
        <circle key={`dot-${curX}`} cx={curX + DOT_W / 2} cy={CELL_H - 1 + 4} r={1.8} fill={on} />
      );
      curX += DOT_W + CELL_GAP;
    } else {
      elements.push(
        <g key={`ch-${curX}`} transform={`translate(${curX}, 4)`}>
          <SevenSegDigit ch={ch} on={on} off={off} />
        </g>
      );
      curX += CELL_W + CELL_GAP;
    }
  }

  return (
    <div style={{ display: 'inline-flex', flexDirection: 'column', alignItems: 'center', gap: 3 }}>
      <svg width={width ?? totalW} height={totalH} viewBox={`0 0 ${totalW} ${totalH}`}
           style={{ background: bg, borderRadius: 4, border: '1px solid rgba(255,255,255,0.08)' }}>
        {elements}
      </svg>
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        {label && (
          <span style={{ fontSize: 9, color: 'rgba(160,180,200,0.45)',
                         textTransform: 'uppercase', letterSpacing: '0.06em' }}>
            {label}
          </span>
        )}
        {unit && (
          <span style={{ fontSize: 9, color: on + 'cc' }}>{unit}</span>
        )}
      </div>
    </div>
  );
};
