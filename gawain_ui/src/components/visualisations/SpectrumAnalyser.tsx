/// Canvas-based spectrum analyser at 60 fps.
///
/// Frequency axis: logarithmic 20 Hz – 20 kHz.
/// Amplitude axis: dB, configurable min/max.
/// Features: gradient fill, smoothed peak hold line, frequency grid.
import React, { useEffect, useRef } from 'react';

interface SpectrumAnalyserProps {
  fft:          Float32Array;   // linear magnitudes, length = fft_bins
  sampleRate?:  number;
  width?:       number;
  height?:      number;
  minDb?:       number;
  maxDb?:       number;
  smoothing?:   number;         // 0–1 (exponential average on display, not analysis)
  fill?:        boolean;
  colorScheme?: 'fire' | 'ice' | 'neon' | string;
  showPeaks?:   boolean;
  showGrid?:    boolean;
}

const MIN_HZ  = 20;
const MAX_HZ  = 20_000;

export const SpectrumAnalyser: React.FC<SpectrumAnalyserProps> = ({
  fft, sampleRate = 44_100,
  width = 300, height = 160,
  minDb = -90, maxDb = 0,
  smoothing = 0.75,
  fill = true,
  colorScheme = 'fire',
  showPeaks = true,
  showGrid = true,
}) => {
  const canvasRef   = useRef<HTMLCanvasElement>(null);
  const smoothed    = useRef(new Float32Array(fft.length));
  const peakHold    = useRef(new Float32Array(fft.length));
  const peakDecay   = useRef(new Float32Array(fft.length));

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const nyquist  = sampleRate / 2;
    const bins     = fft.length;
    const dbRange  = maxDb - minDb;

    // Smooth the incoming FFT magnitudes.
    const sm = smoothed.current;
    for (let i = 0; i < bins; i++) {
      sm[i] = sm[i] * smoothing + fft[i] * (1 - smoothing);
    }

    // Update peak hold.
    const ph  = peakHold.current;
    const pd  = peakDecay.current;
    for (let i = 0; i < bins; i++) {
      if (sm[i] > ph[i]) { ph[i] = sm[i]; pd[i] = 1.5; }
      else { pd[i] = Math.max(0, pd[i] - 0.03); ph[i] = Math.max(sm[i], ph[i] - 0.002); }
    }

    const DPR = window.devicePixelRatio || 1;
    canvas.width  = width  * DPR;
    canvas.height = height * DPR;
    canvas.style.width  = width  + 'px';
    canvas.style.height = height + 'px';
    ctx.scale(DPR, DPR);

    ctx.clearRect(0, 0, width, height);

    // Grid.
    if (showGrid) drawGrid(ctx, width, height, minDb, maxDb);

    // ── Build the spectrum path ──────────────────────────────────────────
    const logMin = Math.log10(MIN_HZ);
    const logMax = Math.log10(Math.min(nyquist, MAX_HZ));

    const freqToX = (hz: number) =>
      ((Math.log10(Math.max(hz, MIN_HZ)) - logMin) / (logMax - logMin)) * width;

    const magToY = (lin: number) => {
      const db = lin > 0 ? 20 * Math.log10(lin) : minDb - 1;
      return height - ((db - minDb) / dbRange) * height;
    };

    // Gradient fill.
    let fillGrad: CanvasGradient | null = null;
    let strokeColor = '#4ecdc4';
    if (fill) {
      fillGrad = ctx.createLinearGradient(0, 0, 0, height);
      if (colorScheme === 'fire') {
        fillGrad.addColorStop(0,   'rgba(229,57,53,0.85)');
        fillGrad.addColorStop(0.4, 'rgba(245,124,0,0.65)');
        fillGrad.addColorStop(1,   'rgba(229,57,53,0.05)');
        strokeColor = '#e53935';
      } else if (colorScheme === 'ice') {
        fillGrad.addColorStop(0,   'rgba(41,182,246,0.85)');
        fillGrad.addColorStop(1,   'rgba(41,182,246,0.05)');
        strokeColor = '#29b6f6';
      } else {
        fillGrad.addColorStop(0,   'rgba(78,205,196,0.75)');
        fillGrad.addColorStop(1,   'rgba(78,205,196,0.04)');
        strokeColor = '#4ecdc4';
      }
    }

    ctx.beginPath();
    let first = true;
    for (let i = 1; i < bins; i++) {
      const hz = (i / bins) * nyquist;
      if (hz > MAX_HZ || hz < MIN_HZ) continue;
      const x = freqToX(hz);
      const y = magToY(sm[i] ?? 0);
      if (first) { ctx.moveTo(x, y); first = false; }
      else ctx.lineTo(x, y);
    }

    if (fill && fillGrad) {
      ctx.lineTo(width, height);
      ctx.lineTo(0, height);
      ctx.closePath();
      ctx.fillStyle = fillGrad;
      ctx.fill();
    }
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth   = 1.5;
    ctx.stroke();

    // ── Peak hold line ───────────────────────────────────────────────────
    if (showPeaks) {
      ctx.beginPath();
      first = true;
      for (let i = 1; i < bins; i++) {
        const hz = (i / bins) * nyquist;
        if (hz > MAX_HZ || hz < MIN_HZ) continue;
        const x = freqToX(hz);
        const y = magToY(ph[i] ?? 0);
        if (first) { ctx.moveTo(x, y); first = false; }
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = 'rgba(255,255,255,0.35)';
      ctx.lineWidth   = 0.8;
      ctx.stroke();
    }

  }, [fft, width, height, minDb, maxDb, smoothing, fill, colorScheme, showPeaks, showGrid, sampleRate]);

  return (
    <canvas
      ref={canvasRef}
      style={{ display: 'block', width, height, borderRadius: 4,
               background: 'rgba(0,0,0,0.3)', border: '1px solid rgba(255,255,255,0.06)' }}
    />
  );
};

// ── Grid helper ───────────────────────────────────────────────────────────────

function drawGrid(
  ctx: CanvasRenderingContext2D,
  w: number, h: number,
  minDb: number, maxDb: number,
) {
  const dbRange = maxDb - minDb;
  const logMin  = Math.log10(MIN_HZ);
  const logMax  = Math.log10(MAX_HZ);

  ctx.strokeStyle = 'rgba(255,255,255,0.06)';
  ctx.lineWidth   = 1;
  ctx.fillStyle   = 'rgba(160,180,200,0.3)';
  ctx.font        = '8px system-ui';

  // dB lines.
  for (let db = Math.ceil(minDb / 10) * 10; db <= maxDb; db += 10) {
    const y = h - ((db - minDb) / dbRange) * h;
    ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(w, y); ctx.stroke();
    if (db > minDb) ctx.fillText(`${db}`, 2, y - 2);
  }

  // Frequency lines.
  for (const hz of [50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000]) {
    const x = ((Math.log10(hz) - logMin) / (logMax - logMin)) * w;
    ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, h); ctx.stroke();
    const label = hz >= 1000 ? `${hz / 1000}k` : `${hz}`;
    ctx.fillText(label, x + 2, h - 3);
  }
}
