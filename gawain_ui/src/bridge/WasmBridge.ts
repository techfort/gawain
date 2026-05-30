/// SharedArrayBuffer bridge — used in JackDAW (browser + WASM) mode.
///
/// The Rust WASM module allocates the SAB and exports a pointer; JavaScript
/// reads the pointer from `__GAWAIN_SAB__` injected by the WASM glue code.
/// Param changes are written back through a second "reverse" SAB or via a
/// JS → WASM function call.
import type { GawainBridge, MessageHandler } from './GawainBridge';
import type { GuiToHost, HostToGui, SabLayout } from '../types/schema';

type WasmExports = {
  set_param_normalised(slot: number, value: number): void;
  get_schema_json(): string;
};

export class WasmBridge implements GawainBridge {
  private handlers: MessageHandler[] = [];
  private readonly f32: Float32Array;
  private readonly exports: WasmExports;
  private disposed = false;
  private _connected = false;

  constructor(
    private readonly sab: SharedArrayBuffer,
    private readonly layout: SabLayout,
    wasmExports: WasmExports,
  ) {
    this.f32     = new Float32Array(sab);
    this.exports = wasmExports;
    this._connected = true;

    // Fetch and broadcast the schema from WASM.
    setTimeout(() => {
      const json: string = wasmExports.get_schema_json();
      const schema = JSON.parse(json);
      this.dispatch({ type: 'schema', schema });
    }, 0);
  }

  get connected(): boolean { return this._connected; }

  send(msg: GuiToHost): void {
    if (msg.type === 'param_change') {
      // Look up param slot from the schema (caller must maintain the index).
      // In practice the React state manager does this lookup.
      this.exports.set_param_normalised(
        (msg as unknown as { slot: number }).slot ?? 0,
        msg.value,
      );
      this.dispatch({ type: 'param_update', param_id: msg.param_id, value: msg.value });
    }
  }

  onMessage(handler: MessageHandler): void {
    this.handlers.push(handler);
  }

  dispose(): void {
    this.disposed = true;
    this._connected = false;
  }

  // ── SAB readers (called by useAnalysisData at 60 fps) ────────────────────

  readFft(out: Float32Array): number {
    const seq0 = this.f32[this.layout.slot_sequence]!;
    if ((seq0 | 0) & 1) return 0; // write in progress
    const bins = Math.min(this.f32[this.layout.slot_fft_size]! | 0, out.length, this.layout.fft_bins);
    out.set(this.f32.subarray(this.layout.slot_fft_start, this.layout.slot_fft_start + bins));
    const seq1 = this.f32[this.layout.slot_sequence]!;
    return seq1 === seq0 ? bins : 0;
  }

  readWaveform(out: Float32Array): number {
    const seq0 = this.f32[this.layout.slot_sequence]!;
    if ((seq0 | 0) & 1) return 0;
    const n = Math.min(this.layout.waveform_samples, out.length);
    out.set(this.f32.subarray(this.layout.slot_waveform_start, this.layout.slot_waveform_start + n));
    const seq1 = this.f32[this.layout.slot_sequence]!;
    return seq1 === seq0 ? n : 0;
  }

  readLevels(): [number, number, number, number] {
    return [
      this.f32[this.layout.slot_level_l]!,
      this.f32[this.layout.slot_level_r]!,
      this.f32[this.layout.slot_peak_l]!,
      this.f32[this.layout.slot_peak_r]!,
    ];
  }

  private dispatch(msg: HostToGui) {
    this.handlers.forEach(h => h(msg));
  }
}
