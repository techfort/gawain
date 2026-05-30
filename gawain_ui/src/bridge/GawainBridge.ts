/// Abstract bridge interface — implemented by WebSocketBridge (plugin/DAW mode)
/// and WasmBridge (JackDAW browser mode).
import type { GuiToHost, HostToGui } from '../types/schema';

export type MessageHandler = (msg: HostToGui) => void;

export interface GawainBridge {
  /** Send a control event to the DSP host. */
  send(msg: GuiToHost): void;
  /** Register a callback for messages arriving from the host. */
  onMessage(handler: MessageHandler): void;
  /** Tear down the connection. */
  dispose(): void;
  /** True while the connection is live. */
  readonly connected: boolean;
}

/** Factory: auto-detect the right bridge based on the runtime environment. */
export function createBridge(): GawainBridge {
  // WASM / JackDAW: SharedArrayBuffer is available.
  if (typeof SharedArrayBuffer !== 'undefined' && (globalThis as Record<string, unknown>).__GAWAIN_SAB__) {
    // Dynamic import to keep the WASM bridge out of the plugin bundle.
    throw new Error('Use WasmBridge directly in JackDAW mode');
  }
  // Native plugin WebView: the host injects a WebSocket URL.
  const wsUrl: string | undefined = (globalThis as Record<string, unknown>).__GAWAIN_WS_URL__ as string | undefined;
  if (wsUrl) {
    const { WebSocketBridge } = require('./WebSocketBridge');
    return new WebSocketBridge(wsUrl);
  }
  // Dev fallback: mock bridge.
  return new MockBridge();
}

// ── Mock bridge for development ───────────────────────────────────────────────

class MockBridge implements GawainBridge {
  connected = true;
  private handlers: MessageHandler[] = [];

  send(_msg: GuiToHost): void {
    // In dev mode, echo param changes back so sliders respond.
    if (_msg.type === 'param_change') {
      this.dispatch({ type: 'param_update', param_id: _msg.param_id, value: _msg.value });
    }
  }

  onMessage(handler: MessageHandler): void {
    this.handlers.push(handler);
    // Send a mock schema after a tick so the UI can render.
    setTimeout(() => this.dispatch(MOCK_SCHEMA_MESSAGE), 50);
  }

  dispose(): void { this.connected = false; }

  private dispatch(msg: HostToGui) {
    this.handlers.forEach(h => h(msg));
  }
}

// ── Minimal mock schema for standalone dev ────────────────────────────────────

const MOCK_SCHEMA_MESSAGE: HostToGui = {
  type: 'schema',
  schema: {
    plugin_id: 'dev.mock',
    plugin_name: 'Dev Preview',
    version: '0.1.0',
    theme: {
      name: 'dark', accent: '#4ecdc4', background: '#0d0d14',
      surface: '#1a1a2e', text: '#e0e0e8', text_dim: 'rgba(200,200,220,0.45)',
    },
    size: [640, 400],
    sab_layout: {
      byte_length: 8476, slot_sequence: 0, slot_fft_size: 1,
      slot_fft_start: 2, fft_bins: 1024, slot_waveform_size: 1026,
      slot_waveform_start: 1027, waveform_samples: 1024,
      slot_level_l: 2051, slot_level_r: 2052, slot_peak_l: 2053,
      slot_peak_r: 2054, slot_params_start: 2055, max_params: 64,
    },
    params: [
      { id: 'cutoff',     label: 'Cutoff',   min: 100,  max: 8000, default: 2000, unit: 'Hz', curve: { type: 'logarithmic' } },
      { id: 'feedback',   label: 'Feedback', min: 0,    max: 0.9,  default: 0.3,  unit: '%',  curve: { type: 'linear' } },
      { id: 'delay_time', label: 'Time',     min: 10,   max: 1000, default: 200,  unit: 'ms', curve: { type: 'linear' } },
      { id: 'bypass',     label: 'Bypass',   min: 0,    max: 1,    default: 0,    unit: '',   curve: { type: 'linear' }, stepped: 2 },
    ],
    layout: {
      kind: 'split', direction: 'horizontal',
      children: [
        {
          kind: 'panel', title: 'Controls', width: 220,
          children: [
            { kind: 'knob', param: 'cutoff',     label: 'Cutoff',   size: 'large',  color: '#4ecdc4', curve: 'logarithmic', show_value: true },
            { kind: 'knob', param: 'feedback',   label: 'Feedback', size: 'medium', color: '#e94560', curve: 'linear',      show_value: true },
            { kind: 'slider', param: 'delay_time', label: 'Delay Time', orientation: 'horizontal', color: '#45b7d1', curve: 'linear', show_value: true },
            { kind: 'toggle', param: 'bypass', label: 'Bypass', style: 'switch' },
          ],
        },
        {
          kind: 'panel', title: 'Analysis',
          children: [
            { kind: 'spectrum_analyser', fft_size: 1024, min_db: -90, max_db: 0, smoothing: 0.8, fill: true, color_scheme: 'fire', show_peaks: true, show_grid: true },
            { kind: 'waveform', duration_ms: 50, fill: false, trigger: 'free' },
            { kind: 'level_meter', channels: 2, peak_hold: true, decay_ms: 2000, rms: false },
          ],
        },
      ],
    },
  },
};
