// Mirror of gawain_gui::schema — keep in sync with the Rust types.

export interface ThemeSchema {
  name: string;
  accent: string;
  background: string;
  surface: string;
  text: string;
  text_dim: string;
}

export type CurveSchema =
  | { type: 'linear' }
  | { type: 'logarithmic' }
  | { type: 'exponential'; exponent: number }
  | { type: 'square_root' };

export interface ParamSchema {
  id: string;
  label: string;
  min: number;
  max: number;
  default: number;
  unit: string;
  curve: CurveSchema;
  stepped?: number;
}

export interface SabLayout {
  byte_length: number;
  slot_sequence: number;
  slot_fft_size: number;
  slot_fft_start: number;
  fft_bins: number;
  slot_waveform_size: number;
  slot_waveform_start: number;
  waveform_samples: number;
  slot_level_l: number;
  slot_level_r: number;
  slot_peak_l: number;
  slot_peak_r: number;
  slot_params_start: number;
  max_params: number;
}

export type LayoutSchema =
  | { kind: 'split'; direction: string; children: LayoutSchema[] }
  | { kind: 'grid'; cols: number; rows: number; children: LayoutSchema[] }
  | { kind: 'panel'; title?: string; width?: number; height?: number; padding?: number; children: LayoutSchema[] }
  | { kind: 'section'; title: string; collapsible: boolean; children: LayoutSchema[] }
  | { kind: 'row'; children: LayoutSchema[] }
  | { kind: 'stack'; children: LayoutSchema[] }
  | { kind: 'knob'; param: string; label?: string; size: string; color?: string; curve: string; stepped?: number; show_value: boolean }
  | { kind: 'slider'; param: string; label?: string; orientation: string; color?: string; curve: string; show_value: boolean }
  | { kind: 'toggle'; param: string; label?: string; style: string; color?: string }
  | { kind: 'button'; param?: string; label: string; action: string; color?: string }
  | { kind: 'xy_pad'; param_x: string; param_y: string; label_x?: string; label_y?: string; size?: number }
  | { kind: 'radio'; param: string; label?: string; options: string[]; style: string }
  | { kind: 'digit_display'; param?: string; label?: string; digits: number; decimal: number; style: string; unit?: string }
  | { kind: 'analog_gauge'; param?: string; label?: string; style: string; segments: number; size?: number }
  | { kind: 'level_meter'; channels: number; peak_hold: boolean; decay_ms: number; rms: boolean; width?: number; height?: number }
  | { kind: 'envelope_display'; attack?: string; decay?: string; sustain?: string; release?: string; height?: number }
  | { kind: 'spectrum_analyser'; height?: number; fft_size: number; min_db: number; max_db: number; smoothing: number; fill: boolean; color_scheme: string; show_peaks: boolean; show_grid: boolean }
  | { kind: 'waveform'; height?: number; duration_ms: number; fill: boolean; trigger: string }
  | { kind: 'oscilloscope'; height?: number; time_div: number; channels: number }
  | { kind: 'phase_meter'; size?: number };

export interface GuiSchema {
  plugin_id: string;
  plugin_name: string;
  version: string;
  theme: ThemeSchema;
  size: [number, number];
  params: ParamSchema[];
  layout: LayoutSchema;
  sab_layout: SabLayout;
}

export interface ParamValueSnapshot {
  param_id: string;
  value: number;   // normalised 0-1
  raw: number;
}

export type HostToGui =
  | { type: 'schema'; schema: GuiSchema }
  | { type: 'state_snapshot'; params: ParamValueSnapshot[] }
  | { type: 'param_update'; param_id: string; value: number }
  | { type: 'transport'; bpm: number; playing: boolean; pos_samples: number };

export type GuiToHost =
  | { type: 'param_change'; param_id: string; value: number }
  | { type: 'begin_gesture'; param_id: string }
  | { type: 'end_gesture'; param_id: string }
  | { type: 'request_state' }
  | { type: 'reset_param'; param_id: string }
  | { type: 'load_preset'; name: string }
  | { type: 'save_preset'; name: string };

// ── Curve math (mirrors Rust CurveSchema) ─────────────────────────────────────

export function denormalize(t: number, schema: ParamSchema): number {
  const { min, max, curve } = schema;
  let shaped: number;
  switch (curve.type) {
    case 'logarithmic': {
      const logMin = Math.log(Math.max(min, 1e-6));
      const logMax = Math.log(Math.max(max, 1e-6));
      shaped = Math.exp(logMin + t * (logMax - logMin));
      break;
    }
    case 'exponential':
      shaped = Math.pow(t, curve.exponent);
      break;
    case 'square_root':
      shaped = Math.sqrt(t);
      break;
    default:
      shaped = t;
  }
  return min + shaped * (max - min);
}

export function normalize(v: number, schema: ParamSchema): number {
  const { min, max, curve } = schema;
  const linear = (v - min) / Math.max(max - min, 1e-10);
  switch (curve.type) {
    case 'logarithmic': {
      const logMin = Math.log(Math.max(min, 1e-6));
      const logMax = Math.log(Math.max(max, 1e-6));
      const logV   = Math.log(Math.max(v, 1e-6));
      return Math.max(0, Math.min(1, (logV - logMin) / (logMax - logMin)));
    }
    case 'exponential':
      return Math.max(0, Math.min(1, Math.pow(linear, 1 / curve.exponent)));
    case 'square_root':
      return Math.max(0, Math.min(1, linear * linear));
    default:
      return Math.max(0, Math.min(1, linear));
  }
}

export function formatValue(raw: number, schema: ParamSchema, decimals = 2): string {
  if (schema.unit === 'Hz' || schema.unit === 'hz') {
    return raw >= 1000 ? `${(raw / 1000).toFixed(1)}k` : raw.toFixed(1);
  }
  if (schema.unit === 'ms' || schema.unit === 'MS') return `${raw.toFixed(decimals)}ms`;
  if (schema.unit === '%')                           return `${(raw * 100).toFixed(1)}%`;
  if (schema.unit === 'dB' || schema.unit === 'db') return `${raw.toFixed(1)}dB`;
  return raw.toFixed(decimals);
}
