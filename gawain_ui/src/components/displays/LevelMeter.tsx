/// Stereo peak+RMS level meter with decaying peak hold indicators.
import React, { useEffect, useRef } from 'react';

interface LevelMeterProps {
  levelL:    number;   // RMS linear 0–1
  levelR:    number;
  peakL:     number;   // peak linear 0–1 (with hold)
  peakR:     number;
  channels?: number;
  peakHold?: boolean;
  width?:    number;
  height?:   number;
}

const BAR_W     = 10;
const BAR_GAP   = 3;
const GREEN_END  = 0.6;
const YELLOW_END = 0.85;

function dbToNorm(linear: number): number {
  if (linear <= 0) return 0;
  const db = 20 * Math.log10(linear);
  return Math.max(0, Math.min(1, (db + 60) / 60));
}

function colorForLevel(norm: number): string {
  if (norm < GREEN_END)  return '#2ecc71';
  if (norm < YELLOW_END) return '#f5a623';
  return '#e94560';
}

interface BarProps {
  level: number;
  peak:  number;
  height: number;
  peakHold: boolean;
}

function Bar({ level, peak, height, peakHold }: BarProps) {
  const norm     = dbToNorm(level);
  const peakNorm = dbToNorm(peak);
  const fillH    = norm * height;
  const peakY    = (1 - peakNorm) * height;

  // Segment colors.
  const greenH  = Math.min(fillH, GREEN_END * height);
  const yellowH = Math.min(fillH, YELLOW_END * height) - greenH;
  const redH    = Math.max(0, fillH - YELLOW_END * height);

  return (
    <svg width={BAR_W} height={height}>
      {/* Background */}
      <rect x={0} y={0} width={BAR_W} height={height} fill="rgba(0,0,0,0.4)" rx={2} />
      {/* Green zone */}
      {greenH > 0 && (
        <rect x={0} y={height - greenH} width={BAR_W} height={greenH} fill="#2ecc7188" />
      )}
      {/* Yellow zone */}
      {yellowH > 0 && (
        <rect x={0} y={height - greenH - yellowH} width={BAR_W} height={yellowH} fill="#f5a62388" />
      )}
      {/* Red zone */}
      {redH > 0 && (
        <rect x={0} y={height - fillH} width={BAR_W} height={redH} fill="#e9456088" />
      )}
      {/* Peak hold */}
      {peakHold && peakNorm > 0.001 && (
        <rect x={0} y={peakY - 1} width={BAR_W} height={2}
              fill={colorForLevel(peakNorm)}
              style={{ filter: peakNorm > YELLOW_END ? 'drop-shadow(0 0 3px #e94560)' : 'none' }} />
      )}
    </svg>
  );
}

export const LevelMeter: React.FC<LevelMeterProps> = ({
  levelL, levelR, peakL, peakR,
  channels = 2, peakHold = true,
  width, height = 120,
}) => {
  const ch   = Math.min(channels, 2);
  const totalW = (BAR_W + BAR_GAP) * ch - BAR_GAP + 2;

  return (
    <div style={{ display: 'inline-flex', flexDirection: 'row', alignItems: 'flex-end',
                  gap: BAR_GAP, width: width ?? totalW }}>
      <Bar level={levelL} peak={peakL} height={height} peakHold={peakHold} />
      {ch > 1 && (
        <Bar level={levelR} peak={peakR} height={height} peakHold={peakHold} />
      )}
    </div>
  );
};
