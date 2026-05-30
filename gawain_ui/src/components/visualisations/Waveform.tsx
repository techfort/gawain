/// Canvas-based oscilloscope / waveform display.
///
/// Renders a ring-buffer of audio samples as a scrolling or triggered waveform.
/// Trigger modes: Free (scrolling), RisingEdge, FallingEdge.
import React, { useEffect, useRef } from 'react';

interface WaveformProps {
  wave:      Float32Array;   // samples –1 to +1
  width?:    number;
  height?:   number;
  color?:    string;
  fill?:     boolean;
  trigger?:  'free' | 'rising_edge' | 'falling_edge';
}

export const Waveform: React.FC<WaveformProps> = ({
  wave, width = 300, height = 80,
  color = '#00d4ff', fill = false,
  trigger = 'free',
}) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || wave.length === 0) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const DPR = window.devicePixelRatio || 1;
    canvas.width  = width  * DPR;
    canvas.height = height * DPR;
    canvas.style.width  = width  + 'px';
    canvas.style.height = height + 'px';
    ctx.scale(DPR, DPR);

    ctx.clearRect(0, 0, width, height);

    // Find trigger point.
    let start = 0;
    if (trigger === 'rising_edge') {
      const threshold = 0.02;
      for (let i = 1; i < wave.length; i++) {
        if ((wave[i - 1]!) < threshold && (wave[i]!) >= threshold) { start = i; break; }
      }
    } else if (trigger === 'falling_edge') {
      const threshold = -0.02;
      for (let i = 1; i < wave.length; i++) {
        if ((wave[i - 1]!) > threshold && (wave[i]!) <= threshold) { start = i; break; }
      }
    }

    const cy   = height / 2;
    const n    = Math.min(wave.length - start, wave.length);
    const step = n / width;

    // Fill gradient.
    let grad: CanvasGradient | null = null;
    if (fill) {
      grad = ctx.createLinearGradient(0, 0, 0, height);
      grad.addColorStop(0,   color + '55');
      grad.addColorStop(0.5, color + '22');
      grad.addColorStop(1,   color + '05');
    }

    // Centre line.
    ctx.strokeStyle = 'rgba(255,255,255,0.06)';
    ctx.lineWidth   = 1;
    ctx.beginPath(); ctx.moveTo(0, cy); ctx.lineTo(width, cy); ctx.stroke();

    // Waveform.
    ctx.beginPath();
    for (let px = 0; px < width; px++) {
      const idx = Math.floor(start + px * step) % wave.length;
      const s   = wave[idx] ?? 0;
      const y   = cy - s * cy * 0.92;
      if (px === 0) ctx.moveTo(0, y);
      else ctx.lineTo(px, y);
    }

    if (fill && grad) {
      ctx.lineTo(width, cy); ctx.lineTo(0, cy); ctx.closePath();
      ctx.fillStyle = grad; ctx.fill();
    }
    ctx.strokeStyle = color;
    ctx.lineWidth   = 1.5;
    ctx.shadowColor = color;
    ctx.shadowBlur  = 4;
    ctx.stroke();
    ctx.shadowBlur  = 0;

  }, [wave, width, height, color, fill, trigger]);

  return (
    <canvas
      ref={canvasRef}
      style={{ display: 'block', width, height, borderRadius: 4,
               background: 'rgba(0,0,0,0.3)', border: '1px solid rgba(255,255,255,0.06)' }}
    />
  );
};
