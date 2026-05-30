# Gawain-Script Language Reference

Gawain-Script is an indentation-based DSL for audio DSP.  
**No curly braces. No semicolons. No types to declare.**  
A `.gawain` file is the single source of truth for a plugin's parameters, processing logic, and GUI layout.

---

## File structure

Every `.gawain` file is a sequence of top-level blocks.  
All blocks are optional except `meta`.

```
meta          ← plugin identity (required)
params        ← parameter declarations
process_unified(input)      ← mono/unified processing path
process_stereo(input_L, input_R)  ← discrete stereo path
gui           ← visual layout (omit for headless plugins)
```

Blocks are delimited by indentation — no braces, no `end` keywords.  
The body of a block is everything indented one level deeper than the keyword.

---

## `meta` block

```
meta
    name:    SpaceEcho
    author:  Gawain Audio
    version: 1.0.0
```

| Key | Required | Description |
|---|---|---|
| `name` | yes | Plugin display name. Used as the Rust struct name after PascalCase conversion. |
| `author` | no | Author string, embedded in the generated code. |
| `version` | no | Semantic version string (`major.minor.patch`). |

---

## `params` block

Each line declares one parameter.

### Syntax

```
<name>: <default><unit>  [<min><unit>..<max><unit>  step <step><unit>]
```

### Examples

```
params
    cutoff:      2000Hz  [20Hz..18000Hz    step 10Hz]
    feedback:    40%     [0%..95%          step 1%]
    delay_time:  200ms   [1ms..2000ms      step 1ms]
    drive:       0.5     [0.0..1.0         step 0.01]
    gate_thresh: -40     [-80dB..-10dB     step 1]
    channel:     0       [0..3             step 1]
```

### Supported units

| Suffix | Meaning | Rust type in generated struct |
|---|---|---|
| `Hz` or `hz` | Frequency in hertz | `f32` |
| `ms` | Time in milliseconds | `f32` |
| `s` | Time in seconds | `f32` |
| `%` | Percentage (0–100 stored as float) | `f32` — stored as 0.0–1.0 |
| `dB` or `db` | Decibels | `f32` |
| *(none)* | Dimensionless | `f32` |

### Stepped parameters

Any parameter with `step 1` and integer range becomes a discrete selector.  
Use these for radio buttons, channel switches, or wave-type pickers:

```
params
    filter_type: 0  [0..3  step 1]   # 0=LP 1=HP 2=BP 3=Notch
    wave:        0  [0..3  step 1]   # 0=Sine 1=Tri 2=Sq 3=Saw
```

### Signed values

Ranges can include negative values. Both leading minus and plus are valid:

```
params
    output_gain: 0   [-24dB..+6dB  step 0.5]
    pan:         0   [-1.0..+1.0   step 0.01]
```

---

## `process_unified` block

Processes a **single polymorphic stream** — suitable for mono inserts,
mid/side processing, or any path where both channels are treated identically.

```
process_unified(input)
    wet    = input.delay(delay_time, feedback)
    output = wet.lowpass(cutoff)
    return output
```

- `input` is the name you choose for the incoming stream.
- Statements are assignments (`name = expr`) or a final `return expr`.
- Variables are local to the block and refer to streams or scalar values.

---

## `process_stereo` block

Provides **two independent named stream arguments** for asymmetric routing.

```
process_stereo(input_L, input_R)
    wet_L = input_L.delay(delay_time,        feedback)
    wet_R = input_R.delay(delay_time * 1.08, feedback)
    out_L = wet_L.lowpass(cutoff)
    out_R = wet_R.lowpass(cutoff)
    return out_L, out_R
```

- The `return` statement accepts a comma-separated pair for stereo output.
- Each path is completely independent — different filters, different state.

---

## Expressions

### Arithmetic

Standard infix operators, evaluated left to right with standard precedence:

```
time * 1.08          # scalar multiplication
cutoff + 200Hz       # add an offset
drive ** 2           # exponentiation (power)
1.0 - dry_wet        # complement
```

### Method calls (DSP operations)

Methods are chained onto stream variables:

```
signal.lowpass(cutoff)
signal.highpass(lo_cut)
signal.delay(time, feedback)
signal.gain(amount)
signal.mix(other_stream, wet_amount)
```

See [DSP Primitives](dsp-primitives.md) for the full list.

### Referencing parameters

Inside a process block, parameter names resolve to their current runtime values:

```
params
    rate: 2Hz  [0.1Hz..20Hz step 0.1Hz]

process_unified(input)
    modulated = input.lowpass(rate * 500)   # rate is a live f32
    return modulated
```

### Arithmetic on parameter values

```
process_stereo(input_L, input_R)
    wet_L = input_L.delay(delay_time,         feedback)
    wet_R = input_R.delay(delay_time * 1.13,  feedback * 0.9)
    return wet_L, wet_R
```

You can use any arithmetic expression wherever a scalar value is expected.

### Inline literal values with units

Numeric literals inside process blocks can carry units for readability:

```
process_unified(input)
    pre    = input.delay(18ms, 0%)
    reverb = pre.delay(room_size * 120ms, 72%)
    return input.mix(reverb, dry_wet)
```

Units on literals are parsed and stripped — the value is used as a raw `f32`.

---

## Comments

Lines beginning with `#` are ignored:

```
params
    # Main delay controls
    time: 400ms [10ms..800ms step 1ms]

process_unified(input)
    # Apply delay then low-pass (tape EQ simulation)
    wet = input.delay(time, feedback)
    return wet.lowpass(cutoff)
```

---

## Variable scoping rules

- Variables declared in `process_unified` are local to that block.
- Variables declared in `process_stereo` are local to that block.
- The two blocks **do not share state** — each has its own independent DSP objects.
- Re-using a variable name shadows the previous value:

```
process_unified(input)
    signal = input.highpass(lo_cut)    # reassigned below
    signal = signal.lowpass(hi_cut)    # shadows first binding
    return signal
```

---

## Full example

```
meta
    name: ColdRoom
    author: Gawain Audio
    version: 1.0.0

params
    size:     60%    [5%..100%     step 1%]
    damping:  5000Hz [500Hz..18000Hz step 100Hz]
    lo_cut:   60Hz   [20Hz..400Hz  step 10Hz]
    pre_del:  18ms   [0ms..80ms    step 1ms]
    dry_wet:  40%    [0%..100%     step 1%]

process_unified(input)
    # Distance
    pre      = input.delay(pre_del, 0%)

    # Reverb tail via recirculating delay
    tail     = pre.delay(size * 120ms, 70%)
    tail     = tail.lowpass(damping)
    tail     = tail.highpass(lo_cut)

    return input.mix(tail, dry_wet)

process_stereo(input_L, input_R)
    pre_L    = input_L.delay(pre_del,        0%)
    pre_R    = input_R.delay(pre_del * 1.05, 0%)

    tail_L   = pre_L.delay(size * 120ms, 70%)
    tail_R   = pre_R.delay(size * 137ms, 70%)

    tail_L   = tail_L.lowpass(damping).highpass(lo_cut)
    tail_R   = tail_R.lowpass(damping).highpass(lo_cut)

    return input_L.mix(tail_L, dry_wet),
           input_R.mix(tail_R, dry_wet)
```

---

## Compilation pipeline

```
.gawain file
    │
    ▼  gawain_compiler::lexer::lex()
[Token stream]
    │
    ▼  gawain_compiler::parser::parse()
Script { meta, params, process_unified, process_stereo, gui }
    │
    ▼  gawain_compiler::codegen::generate()
Rust source — struct + impl AudioProcessor + impl StereoProcessor
```

The generated struct pre-allocates all state (delay lines, filter biquad
coefficients, oscillator phase) during `new()`, binding it to the heap once.
The `process()` method is a tight, branchless loop with zero allocations.
