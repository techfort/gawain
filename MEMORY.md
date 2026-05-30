# Gawain Memory Layout & State Sovereignty Specification

This document details the real-time memory architecture of the Gawain framework. It outlines how state serialization maps to programmatic control layers, how the audio thread isolates memory, and how data sovereignty is managed in collaborative cloud scenarios.

---

## 1. Dual-Tier Memory Architecture

To completely eliminate real-time audio drops, Gawain splits memory into two completely isolated heaps with strict boundaries.

### A. The Non-Real-Time Heap (Control & Topology State)
* **Allocation Context:** Executed on initial plugin load, instantiation, or major configuration changes.
* **Operations Allowed:** Allocation of large ring buffers, loading ML network weights into memory, parsing JSON configurations, and standard OS heap mutations (`Box`, `Rc`, `Arc`).
* **Governance:** Managed entirely by standard Rust lifetimes and thread-safe reference counters outside the processing loop.

### B. The Real-Time Ring (Zero-Allocation Track)
* **Allocation Context:** Executed 44,100 or 96,000 times per second inside the audio processing block loop.
* **Operations Allowed:** Pure pointer arithmetic, math indexing over pre-allocated arrays, updating primitives via atomics, and lock-free memory mutations.
* **Prohibited Operations:** **No `malloc` or `free` calls.** No dynamic mutex locking. No OS system logging or network writing.

[Control Thread]                                       [Audio Thread]
(Allocates State) ───[Lock-Free SPSC Ring Buffer]───► (Processes Samples)
(Atomic Updates)


---

## 2. State Serialization-as-Data Schema

Because the Gawain framework treats state entirely as schema-verifiable data (`Serde` + JSON/MessagePack), the memory representation of a running plugin is completely decoupled from its graphical user interface.

Every parameter within a `.gawain` script registers a unique, deterministic JSON path tag. This design guarantees the following features:

* **Instant Snapshotting:** JackDAW can query the in-memory data tree of a plugin at any sample block boundaries, returning a lightweight text payload of current values.
* **Headless Rehydration:** Greenknight can consume this JSON string, instantiate an identical headless instance, and immediately populate its memory pointers with bit-perfect parity.

### Core Parameter Layout Example

```json
{
  "gawain_plugin_identity": "SpaceEcho",
  "schema_version": "3.0.0",
  "memory_map": {
    "parameters": {
      "time": { "type": "Duration", "value": 500.0, "unit": "ms" },
      "feedback": { "type": "Percentage", "value": 0.40, "unit": "decimal" },
      "cutoff": { "type": "Frequency", "value": 2000.0, "unit": "Hz" }
    },
    "internal_buffers": {
      "delay_line_allocated_bytes": 352800
    }
  }
}
3. Data Sovereignty & Collaborative Immutability
When tracking state mutations inside JackDAW (browser collaboration) or processing automated mix workflows inside Greenknight (cloud infrastructure), Gawain relies on a semantic, immutable change log approach instead of destructive memory overrides.

State as a Timeline: Changes made to a plugin are treated as a stream of immutable transformations appended to the project history graph.

Deterministic Rewinding: Because every parameter state change is tracked alongside an absolute sample position, the framework can easily reconstruct the exact memory matrix of any track or plugin at any specific timeline marker.

Data Protection: All operational state structures pass through data-sovereign boundaries cleanly. Users maintain complete local control over their core files, as project configurations are completely decoupled from closed-source binary storage formats.
