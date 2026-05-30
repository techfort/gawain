//! # gawain_gui
//!
//! Decoupled GUI bridge for the Gawain audio framework.
//!
//! ## Architecture
//!
//! ```text
//! ┌──────────────────────────────────────────────────────────┐
//! │                    Host / DAW process                    │
//! │                                                          │
//! │  ┌──────────────┐       JSON/WS      ┌───────────────┐  │
//! │  │  React GUI   │◄──────────────────►│   GuiBridge   │  │
//! │  │  (WebView /  │                    │ (control thrd)│  │
//! │  │   Browser)   │                    └───────┬───────┘  │
//! │  └──────────────┘                            │ SPSC      │
//! │         ▲                                    ▼           │
//! │         │ SharedArrayBuffer (analysis) ┌─────────────┐  │
//! │         └──────────────────────────────│  DSP Thread  │  │
//! │                   (60fps poll)         │ AudioHandle  │  │
//! │                                        └─────────────┘  │
//! └──────────────────────────────────────────────────────────┘
//! ```
//!
//! ## Rendering stack
//!
//! | Layer        | Technology                           |
//! |--------------|--------------------------------------|
//! | UI framework | **React 18** + **TypeScript**        |
//! | Build tool   | **Vite** (fast HMR, ES modules)      |
//! | Controls     | **SVG** (crisp at any DPI)           |
//! | Visualisations | **Canvas 2D** (60fps render loop)  |
//! | Theming      | CSS Custom Properties                |
//! | Plugin mode  | `wry` WebView (or Tauri), WebSocket  |
//! | WASM/browser | SharedArrayBuffer + Atomics          |
//! | Headless     | Omit `gui` block — zero overhead     |
//!
//! ## Developer workflow
//!
//! 1. Add a `gui` block to your `.gawain` file (see `gawain_compiler::gui_ast`).
//! 2. Parse with `gawain_compiler::parse()`.
//! 3. Convert to a `GuiSchema` with `schema::from_gui_ast()`.
//! 4. Call `GuiBridge::from_schema()` to get `(GuiBridge, AudioThreadHandle)`.
//! 5. Move `AudioThreadHandle` to the audio thread; it receives `ParamUpdate`s
//!    and writes `AnalysisBuffer` data each block.
//! 6. The `GuiBridge` lives on the control thread; forward WebView messages to
//!    `on_gui_message()` and send the return value back to the WebView.

pub mod analysis;
pub mod bridge;
pub mod schema;

pub use analysis::AnalysisBuffer;
pub use bridge::{AudioThreadHandle, GuiBridge};
pub use schema::{GuiSchema, GuiToHost, HostToGui, ParamSchema, SabLayout};
