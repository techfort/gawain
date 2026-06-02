# Gawain Multi-Agent Orchestration & Core Subsystems

This document defines the roles, boundaries, communication topologies, and execution constraints of the autonomous AI agents responsible for parsing Gawain-Script, running real-time optimizations, and facilitating headless execution across **JackDAW** and **Greenknight**.

---

## 1. Subsystem Architecture Overview

Gawain relies on three specialized agent personas that operate across compile-time (offline) and runtime (live stream) environments.

   [Developer Text / Node Input]
                 │
                 ▼
     ┌───────────────────────┐
     │  Gawain-Script Agent  │ ── (Parses AST & Generates IR)
     └───────────────────────┘
                 │
                 ▼
     ┌───────────────────────┐
     │ Optimization Agent   │ ── (Computes SIMD & Safe Latency Loops)
     └───────────────────────┘
                 │
                 ▼
┌───────────────────────────────────┐
│       Headless Mix Agent          │
│        (Greenknight Core)         │ ── (Runs real-time ML inference
└───────────────────────────────────┘     & updates parameters via Serde)


---

## 2. Agent Definitions & Constraints

### A. The Gawain-Script Compiler Agent
* **Domain Context:** Abstract Syntax Tree (AST) compilation, grammar parsing, and functional dataflow design.
* **Core Responsibility:** Consumes semantic indentation-based Gawain-Script code (or node-graph structures from JackDAW) and converts it into a safe Intermediate Representation (IR).
* **Constraints:**
  * Must strictly enforce the separation of initialization blocks (`state`/static allocations) from stream processing blocks (`process_unified`/`process_stereo`).
  * If a script declares a stateful primitive (e.g., `.delay()`), this agent must automatically append static initialization parameters to the underlying generated Rust struct.

### B. The Optimization & Vectorization Agent
* **Domain Context:** Systems engineering, LLVM optimization, `core::simd`, and cache-line alignment.
* **Core Responsibility:** Evaluates the generated intermediate code and rewrites standard loop mathematical primitives into platform-native, vectorized operations.
* **Constraints:**
  * **Zero-Allocation Enforcement:** Must run static analysis passes on generated code to guarantee no hidden heap pointers (`Box`, `Vec`, `HashMap`) or panicking routines enter the sample processing loop.
  * WebAssembly Target Matching: When compiling for JackDAW, it must map operations exclusively to 128-bit fixed-width Wasm SIMD intrinsics.

### C. The Headless Mix Agent (Greenknight Core)
* **Domain Context:** Data platform streaming pipelines, Machine Learning inference bridging, and asynchronous telemetry.
* **Core Responsibility:** Operates programmatically on a server cluster. It consumes incoming telemetry or state data (JSON/MessagePack), spins up headless plugin instances, feeds audio streams, and executes non-blocking ML inference loops.
* **Constraints:**
  * **Asynchronous Isolation:** This agent *must never* perform ML inference inside the high-priority audio callback thread. It must interact via lock-free SPSC ring buffers, passing blocks to a lower-priority worker thread, managing dynamic interpolation or crossfading to mask processing latency.

---

## 3. Communication Protocols

Agents collaborate using a highly schema-enforced, data-driven interface to maintain strict system boundaries:

1. **Gawain-Script to Optimization:** Communicates via a strictly typed Abstract Syntax Tree encoded in JSON.
2. **Optimization to Engine Wrapper:** Generates final native `.rs` source chunks or WebAssembly binary footprints.
3. **External Hosts (JackDAW/Greenknight) to Mix Agent:** Updates system contexts using state serialization packets handled by `Serde`.

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:ca08a54f -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

## Session Completion

**When ending a work session**, you MUST complete ALL steps below. Work is NOT complete until `git push` succeeds.

**MANDATORY WORKFLOW:**

1. **File issues for remaining work** - Create issues for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **PUSH TO REMOTE** - This is MANDATORY:
   ```bash
   git pull --rebase
   bd dolt push
   git push
   git status  # MUST show "up to date with origin"
   ```
5. **Clean up** - Clear stashes, prune remote branches
6. **Verify** - All changes committed AND pushed
7. **Hand off** - Provide context for next session

**CRITICAL RULES:**
- Work is NOT complete until `git push` succeeds
- NEVER stop before pushing - that leaves work stranded locally
- NEVER say "ready to push when you are" - YOU must push
- If push fails, resolve and retry until it succeeds
<!-- END BEADS INTEGRATION -->
