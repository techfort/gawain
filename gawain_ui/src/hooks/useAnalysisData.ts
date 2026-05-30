/// Poll the AnalysisBuffer (via SAB or periodic JSON) at display frame rate.
import { useEffect, useRef, useState } from 'react';
import type { WasmBridge } from '../bridge/WasmBridge';

export interface AnalysisSnapshot {
  fft:    Float32Array;   // linear magnitudes, length = fft_bins
  wave:   Float32Array;   // samples –1 to +1, length = waveform_samples
  levelL: number;
  levelR: number;
  peakL:  number;
  peakR:  number;
}

const FFT_BINS       = 1024;
const WAVEFORM_SAMPS = 1024;

/**
 * Returns a `{ snapshot }` object that updates at `fps` frames per second.
 * In WASM mode, reads directly from the SharedArrayBuffer.
 * In WebSocket mode, the analysis data arrives as JSON from the host.
 */
export function useAnalysisData(bridge: WasmBridge | null, fps = 60): AnalysisSnapshot {
  const fftBuf  = useRef(new Float32Array(FFT_BINS));
  const waveBuf = useRef(new Float32Array(WAVEFORM_SAMPS));

  const [snapshot, setSnapshot] = useState<AnalysisSnapshot>({
    fft:    fftBuf.current,
    wave:   waveBuf.current,
    levelL: 0, levelR: 0, peakL: 0, peakR: 0,
  });

  useEffect(() => {
    let rafId: number;
    let lastFrame = 0;
    const interval = 1000 / fps;

    const tick = (now: number) => {
      rafId = requestAnimationFrame(tick);
      if (now - lastFrame < interval) return;
      lastFrame = now;

      if (bridge) {
        // WASM: zero-copy read from SharedArrayBuffer.
        const fftN  = bridge.readFft(fftBuf.current);
        const waveN = bridge.readWaveform(waveBuf.current);
        if (fftN > 0 || waveN > 0) {
          const [lL, lR, pL, pR] = bridge.readLevels();
          setSnapshot({
            fft:    fftBuf.current.slice(0, fftN),
            wave:   waveBuf.current.slice(0, waveN),
            levelL: lL, levelR: lR, peakL: pL, peakR: pR,
          });
        }
      } else {
        // WebSocket mode: generate mock analysis data for dev.
        const t    = now / 1000;
        const fft  = new Float32Array(FFT_BINS);
        const wave = new Float32Array(WAVEFORM_SAMPS);
        for (let i = 0; i < FFT_BINS; i++) {
          const hz    = (i / FFT_BINS) * 22050;
          const decay = 1 / (1 + hz / 2000);
          fft[i]  = decay * (0.3 + 0.1 * Math.sin(t * 3 + i * 0.1));
        }
        for (let i = 0; i < WAVEFORM_SAMPS; i++) {
          wave[i] = 0.5 * Math.sin(2 * Math.PI * 440 * (i / 44100) + t);
        }
        setSnapshot({
          fft, wave,
          levelL: 0.35 + 0.1 * Math.sin(t * 2),
          levelR: 0.30 + 0.1 * Math.cos(t * 2),
          peakL:  0.85,
          peakR:  0.82,
        });
      }
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [bridge, fps]);

  return snapshot;
}
