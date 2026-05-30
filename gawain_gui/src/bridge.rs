/// GUI ↔ DSP bridge.
///
/// The bridge decouples the control thread (which owns the GUI connection)
/// from the audio thread (which processes samples).
///
/// # Thread topology
/// ```text
/// ┌─────────────┐   JSON/WS    ┌──────────────┐
/// │  React GUI  │◄────────────►│  GuiBridge   │  ← control thread
/// └─────────────┘              └──────┬───────┘
///                                     │ SPSC (ParamUpdate)
///                              ┌──────▼───────┐
///                              │  DSP Thread  │  → writes AnalysisBuffer
///                              └──────────────┘
///                                     │ lock-free read
///                              ┌──────▼───────┐
///                              │ AnalysisBuffer│ → polled by GUI at 60fps
///                              └──────────────┘
/// ```
use std::collections::HashMap;
use std::sync::Arc;

use gawain_core::{spsc, ParamUpdate};
use crate::{
    analysis::AnalysisBuffer,
    schema::{GuiSchema, GuiToHost, HostToGui, ParamValueSnapshot},
};

/// Maximum number of queued parameter events flowing GUI → DSP.
const PARAM_QUEUE_CAPACITY: usize = 64;

/// One entry in the parameter registry.
#[derive(Debug, Clone)]
pub struct ParamEntry {
    pub id:      String,
    pub label:   String,
    pub min:     f32,
    pub max:     f32,
    pub default: f32,
    pub current: f32,       // current normalised value [0,1]
    /// DSP-side slot index for the `AnalysisBuffer::param_values` array.
    pub slot:    usize,
}

/// Control-thread handle.  Owns the WebSocket/WebView connection and the
/// SPSC sender to the audio thread.
/// The `_queue` Box in `AudioThreadHandle` owns the SPSC storage.
/// `GuiBridge` (with the Sender) MUST be dropped before or simultaneously with
/// the `AudioThreadHandle`. In plugin code they are always co-located.
pub struct GuiBridge {
    params:       Vec<ParamEntry>,
    param_index:  HashMap<String, usize>,
    param_tx:     spsc::Sender<ParamUpdate, PARAM_QUEUE_CAPACITY>,
    pub analysis: Arc<Box<AnalysisBuffer>>,
    schema:       GuiSchema,
}

impl GuiBridge {
    /// Build a bridge from a compiled `GuiSchema`.
    pub fn from_schema(schema: GuiSchema) -> (Self, AudioThreadHandle) {
        let analysis = Arc::new(Box::new(AnalysisBuffer::new()));

        let (param_tx, param_rx, param_queue) =
            spsc::channel::<ParamUpdate, PARAM_QUEUE_CAPACITY>();

        // Build param registry from schema.
        let params: Vec<ParamEntry> = schema
            .params
            .iter()
            .enumerate()
            .map(|(slot, p)| {
                let current = schema
                    .params
                    .iter()
                    .find(|q| q.id == p.id)
                    .map(|q| q.default)
                    .unwrap_or(0.0);
                ParamEntry {
                    id:      p.id.clone(),
                    label:   p.label.clone(),
                    min:     p.min,
                    max:     p.max,
                    default: p.default,
                    current: normalise(current, p.min, p.max),
                    slot,
                }
            })
            .collect();

        let param_index: HashMap<String, usize> = params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i))
            .collect();

        let audio_handle = AudioThreadHandle {
            param_rx,
            _queue: param_queue,
            analysis: Arc::clone(&analysis),
        };

        let bridge = Self {
            params,
            param_index,
            param_tx,
            analysis,
            schema,
        };

        (bridge, audio_handle)
    }

    // ── Inbound from GUI ───────────────────────────────────────────────────

    /// Process a JSON message from the WebView/WebSocket.
    pub fn on_gui_message(&mut self, json: &str) -> Option<String> {
        let msg: GuiToHost = serde_json::from_str(json).ok()?;
        match msg {
            GuiToHost::ParamChange { param_id, value } => {
                self.set_param_normalised(&param_id, value);
                None
            }
            GuiToHost::ResetParam { param_id } => {
                if let Some(&idx) = self.param_index.get(&param_id) {
                    let default = self.params[idx].default;
                    let min = self.params[idx].min;
                    let max = self.params[idx].max;
                    let norm = normalise(default, min, max);
                    self.set_param_normalised(&param_id, norm);
                }
                None
            }
            GuiToHost::RequestState => {
                let snapshot = self.build_state_snapshot();
                serde_json::to_string(&snapshot).ok()
            }
            GuiToHost::BeginGesture { .. } | GuiToHost::EndGesture { .. } => None,
            GuiToHost::LoadPreset { .. } | GuiToHost::SavePreset { .. } => None,
        }
    }

    /// Push the initial schema + state to the GUI as JSON.
    pub fn handshake_json(&self) -> String {
        let schema_msg = HostToGui::Schema { schema: self.schema.clone() };
        serde_json::to_string(&schema_msg).unwrap_or_default()
    }

    // ── Outbound to GUI ────────────────────────────────────────────────────

    /// Call this when the host automation layer changes a parameter value.
    pub fn notify_param_change(&mut self, param_id: &str, raw_value: f32) -> Option<String> {
        if let Some(&idx) = self.param_index.get(param_id) {
            let entry = &mut self.params[idx];
            entry.current = normalise(raw_value, entry.min, entry.max);
            let update = HostToGui::ParamUpdate {
                param_id: param_id.to_owned(),
                value: entry.current,
            };
            serde_json::to_string(&update).ok()
        } else {
            None
        }
    }

    // ── Internal ──────────────────────────────────────────────────────────

    fn set_param_normalised(&mut self, id: &str, norm: f32) {
        if let Some(&idx) = self.param_index.get(id) {
            let entry = &mut self.params[idx];
            let clamped = norm.clamp(0.0, 1.0);
            entry.current = clamped;

            // Enqueue DSP update (non-blocking; if queue full, drop silently).
            let raw = denormalise(clamped, entry.min, entry.max);
            let update = ParamUpdate { param_id: idx as u32, value: raw };
            let _ = self.param_tx.try_send(update);

            // Mirror to analysis buffer for GUI readback.
            self.analysis.write_param(entry.slot, clamped);
        }
    }

    fn build_state_snapshot(&self) -> HostToGui {
        HostToGui::StateSnapshot {
            params: self.params.iter().map(|p| ParamValueSnapshot {
                param_id: p.id.clone(),
                value: p.current,
                raw: denormalise(p.current, p.min, p.max),
            }).collect(),
        }
    }
}

// ── Audio thread handle ────────────────────────────────────────────────────────

/// Moved to the audio thread; used to drain incoming param updates and to
/// write into the `AnalysisBuffer`.
pub struct AudioThreadHandle {
    pub param_rx:  spsc::Receiver<ParamUpdate, PARAM_QUEUE_CAPACITY>,
    _queue:        Box<spsc::SpscQueue<ParamUpdate, PARAM_QUEUE_CAPACITY>>,
    pub analysis:  Arc<Box<AnalysisBuffer>>,
}

impl AudioThreadHandle {
    /// Drain all pending GUI parameter changes; apply them via `apply_fn`.
    /// Call at the top of every audio block.  Zero allocation.
    #[inline]
    pub fn flush_params(&self, mut apply_fn: impl FnMut(u32, f32)) {
        self.param_rx.drain(|upd| apply_fn(upd.param_id, upd.value));
    }

    /// Write a completed FFT analysis frame.  Call inside the audio thread
    /// after running your FFT.  The seqlock ensures the GUI never reads
    /// a partial frame.
    #[inline]
    pub fn push_analysis(
        &self,
        fft_bins:  &[f32],
        waveform:  &[f32],
        waveform_head: &mut usize,
        rms_l: f32, rms_r: f32,
        peak_l: f32, peak_r: f32,
    ) {
        self.analysis.begin_write();
        self.analysis.write_fft(fft_bins);
        self.analysis.write_waveform_block(waveform, waveform_head);
        self.analysis.write_levels(rms_l, rms_r, peak_l, peak_r);
        self.analysis.end_write();
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

#[inline]
fn normalise(v: f32, min: f32, max: f32) -> f32 {
    ((v - min) / (max - min).max(1e-10)).clamp(0.0, 1.0)
}

#[inline]
fn denormalise(t: f32, min: f32, max: f32) -> f32 {
    min + t * (max - min)
}
