#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# Gawain Plugin Example Runner
# Interactive menu: pick a plugin, choose a test signal, override parameters.
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail
IFS=$'\n\t'

# ── Paths ─────────────────────────────────────────────────────────────────────
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGINS_DIR="$ROOT/examples/plugins"
RUNNER="$ROOT/target/release/gawain_runner"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# ── Colours ───────────────────────────────────────────────────────────────────
if [[ -t 1 ]]; then
  R=$'\e[0m'   B=$'\e[1m'     D=$'\e[2m'
  CY=$'\e[36m' GR=$'\e[32m'  YL=$'\e[33m'  RD=$'\e[31m'  BL=$'\e[34m'  WH=$'\e[97m'
else
  R='' B='' D='' CY='' GR='' YL='' RD='' BL='' WH=''
fi

# ── UI primitives ─────────────────────────────────────────────────────────────
banner() {
  clear 2>/dev/null || true
  echo
  echo "${B}${CY}  ╔════════════════════════════════════════════════╗${R}"
  echo "${B}${CY}  ║      Gawain  ·  Plugin Example Runner          ║${R}"
  echo "${B}${CY}  ╚════════════════════════════════════════════════╝${R}"
  echo
}

section()  { echo; echo "${B}${WH}  ── $1 ──${R}"; echo; }
ok()       { echo "  ${GR}✓${R}  $*"; }
info()     { echo "  ${CY}·${R}  $*"; }
warn()     { echo "  ${YL}⚠${R}  $*"; }
prompt()   { printf "  ${CY}%s${R} " "$1"; }   # no trailing newline
hr()       { printf '  %s\n' "$(printf '─%.0s' {1..56})"; }

# ── Build check ───────────────────────────────────────────────────────────────
build_runner() {
  [[ -x "$RUNNER" ]] && return 0
  section "Building gawain_runner (first run only)"
  cargo build -p gawain_runner --release --manifest-path "$ROOT/Cargo.toml" \
    2>&1 | grep -E "^(error|Compiling|Finished)" || true
  [[ -x "$RUNNER" ]] || { echo "  ${RD}✗${R}  Build failed."; exit 1; }
  ok "Built → $RUNNER"
}

# ── Plugin list ───────────────────────────────────────────────────────────────
mapfile -t PLUGINS < <(ls "$PLUGINS_DIR"/*.gawain 2>/dev/null | sort)
(( ${#PLUGINS[@]} )) || { echo "No plugins found in $PLUGINS_DIR"; exit 1; }

plugin_display_name() {
  # Extract `name:` value from the meta block
  grep -m1 '^\s*name:' "$1" 2>/dev/null \
    | sed 's/.*name:[[:space:]]*//' | tr -d '\r\n' || basename "$1" .gawain
}

plugin_tagline() {
  # First non-empty comment line
  grep -m1 '^#[^!]' "$1" 2>/dev/null \
    | sed 's/^#[[:space:]]*//' | cut -c1-55 || echo ""
}

# ── Plugin selection menu ─────────────────────────────────────────────────────
show_plugin_menu() {
  banner
  section "Select a plugin"

  local COLS=("$CY" "$GR" "$YL" "$BL" "$RD" "$WH")
  local n=${#PLUGINS[@]}

  for i in "${!PLUGINS[@]}"; do
    local f="${PLUGINS[$i]}"
    local num=$((i + 1))
    local name; name="$(plugin_display_name "$f")"
    local tag;  tag="$(plugin_tagline "$f")"
    local col="${COLS[$((i % ${#COLS[@]}))]}"
    printf "  ${B}${col}  [%d]${R}  %-16s  ${D}%s${R}\n" "$num" "$name" "$tag"
  done

  echo
  hr
  printf "  ${B}  [0]${R}  ${D}Quit${R}\n"
  hr
  echo
  prompt "plugin>"
}

pick_plugin() {
  while true; do
    show_plugin_menu
    local choice; read -r choice
    if [[ "$choice" == "0" ]]; then
      echo; ok "Bye!"; echo; exit 0
    fi
    if [[ "$choice" =~ ^[0-9]+$ ]] && (( choice >= 1 && choice <= ${#PLUGINS[@]} )); then
      SELECTED_PLUGIN="${PLUGINS[$((choice - 1))]}"
      return
    fi
    warn "Enter a number 1–${#PLUGINS[@]}, or 0 to quit."
    sleep 0.8
  done
}

# ── Input signal selection ────────────────────────────────────────────────────
gen_wav() {
  # $1 = output path
  # Remaining args passed to python
  python3 - "$@" <<'PYEOF'
import struct, math, random, sys

def write_wav(path, samples, sr=44100):
    data = struct.pack(f'<{len(samples)}f', *[max(-1.0, min(1.0, s)) for s in samples])
    with open(path, 'wb') as f:
        f.write(b'RIFF')
        f.write(struct.pack('<I', 36 + len(data)))
        f.write(b'WAVEfmt ')
        f.write(struct.pack('<IHHIIHH', 16, 3, 1, sr, sr * 4, 4, 32))
        f.write(b'data')
        f.write(struct.pack('<I', len(data)))
        f.write(data)

mode = sys.argv[2] if len(sys.argv) > 2 else 'sine'
out  = sys.argv[1]
SR   = 44100

if mode == 'sine':
    freq = float(sys.argv[3]) if len(sys.argv) > 3 else 440.0
    secs = float(sys.argv[4]) if len(sys.argv) > 4 else 3.0
    n    = int(SR * secs)
    fade = int(SR * 0.05)
    samples = []
    for i in range(n):
        env = min(1.0, i / fade) * min(1.0, (n - i) / fade)
        samples.append(math.sin(2 * math.pi * freq / SR * i) * env)
    write_wav(out, samples)

elif mode == 'chord':
    # A minor: A2 + C#3 + E3
    freqs = [220.0, 277.18, 329.63]
    secs  = 3.0
    n     = int(SR * secs)
    fade  = int(SR * 0.06)
    samples = []
    for i in range(n):
        env = min(1.0, i / fade) * min(1.0, (n - i) / (SR * 0.3))
        s   = sum(math.sin(2 * math.pi * f / SR * i) for f in freqs) / len(freqs)
        samples.append(s * env)
    write_wav(out, samples)

elif mode == 'arpeggio':
    # C major arpeggio: C4 D E G A G E D repeating
    notes = [261.63, 293.66, 329.63, 392.00, 440.00, 392.00, 329.63, 293.66]
    note_dur = 0.25   # seconds per note
    total    = note_dur * len(notes) * 2   # two loops
    n        = int(SR * total)
    samples  = []
    for i in range(n):
        t     = i / SR
        ni    = int(t / note_dur) % len(notes)
        f     = notes[ni]
        # Note envelope: attack + decay within each note
        phase = (t % note_dur) / note_dur
        env   = min(1.0, phase * 20) * (1.0 - phase * 0.5)
        samples.append(math.sin(2 * math.pi * f / SR * i) * env * 0.8)
    # Global fade out
    fade_start = int(SR * (total - 0.4))
    for i in range(fade_start, n):
        samples[i] *= 1.0 - (i - fade_start) / (n - fade_start)
    write_wav(out, samples)

elif mode == 'drum':
    # 4 beats of a kick-like click burst
    secs   = 2.0
    n      = int(SR * secs)
    beats  = [0.0, 0.5, 1.0, 1.5]  # 120 BPM quarter notes
    samples = [0.0] * n
    for beat in beats:
        start = int(beat * SR)
        for j in range(min(3000, n - start)):
            t   = j / SR
            env = math.exp(-t * 60)
            f   = 200 * math.exp(-t * 120)        # pitch drop
            s   = math.sin(2 * math.pi * f * t)   # sine body
            s  += random.uniform(-1, 1) * math.exp(-t * 800)  # click transient
            samples[start + j] += s * env * 0.9
    write_wav(out, samples)

elif mode == 'noise':
    secs = 2.0
    n    = int(SR * secs)
    samples = [random.gauss(0, 0.3) for _ in range(n)]
    write_wav(out, samples)
PYEOF
}

show_signal_menu() {
  section "Choose a test signal"
  echo "  ${B}${CY}[1]${R}  Sine tone       ${D}440 Hz, 3 s${R}"
  echo "  ${B}${GR}[2]${R}  Sine tone       ${D}1 kHz, 3 s${R}"
  echo "  ${B}${YL}[3]${R}  Chord           ${D}A minor (220 + 277 + 330 Hz)${R}"
  echo "  ${B}${BL}[4]${R}  Arpeggio        ${D}C major scale loop, 4 s${R}"
  echo "  ${B}${RD}[5]${R}  Drum clicks     ${D}4 kick beats at 120 BPM${R}"
  echo "  ${B}${WH}[6]${R}  White noise     ${D}2 s burst${R}"
  echo "  ${B}${D}[7]${R}  My own WAV file"
  echo
  prompt "signal>"
}

pick_signal() {
  show_signal_menu
  local choice; read -r choice
  case "$choice" in
    1) gen_wav "$TMP/input.wav" sine    440  3 && info "Generated 440 Hz sine" ;;
    2) gen_wav "$TMP/input.wav" sine   1000  3 && info "Generated 1 kHz sine" ;;
    3) gen_wav "$TMP/input.wav" chord        && info "Generated A-minor chord" ;;
    4) gen_wav "$TMP/input.wav" arpeggio     && info "Generated C-major arpeggio" ;;
    5) gen_wav "$TMP/input.wav" drum         && info "Generated drum clicks" ;;
    6) gen_wav "$TMP/input.wav" noise        && info "Generated white noise" ;;
    7)
       prompt "WAV path:"
       local p; read -r p
       [[ -f "$p" ]] || { warn "Not found: $p"; pick_signal; return; }
       cp "$p" "$TMP/input.wav"
       info "Using $p"
       ;;
    *)
       warn "Enter 1–7"
       pick_signal; return ;;
  esac
  INPUT_WAV="$TMP/input.wav"
}

# ── Parameter editor ──────────────────────────────────────────────────────────
edit_params() {
  # Prints gawain_runner --list-params then lets user type overrides.
  section "Parameters for $PLUGIN_NAME"
  "$RUNNER" --plugin "$SELECTED_PLUGIN" --list-params 2>/dev/null || true
  echo
  echo "  Type overrides as  ${B}name=value${R}  (one per line)."
  echo "  Press ${B}Enter${R} on an empty line when done."
  echo

  PARAM_FLAGS=()
  while true; do
    prompt "param>"
    local entry; read -r entry
    [[ -z "$entry" ]] && break
    if [[ "$entry" =~ ^([a-zA-Z_][a-zA-Z0-9_]*)=(.+)$ ]]; then
      local k="${BASH_REMATCH[1]}" v="${BASH_REMATCH[2]}"
      PARAM_FLAGS+=(--param "${k}=${v}")
      ok "  ${k} = ${v}"
    else
      warn "Format: name=value  (e.g. cutoff=2000)"
    fi
  done
}

# ── Output path ───────────────────────────────────────────────────────────────
choose_output() {
  local safe; safe="$(echo "$PLUGIN_NAME" | tr ' ' '_' | tr '[:upper:]' '[:lower:]')"
  local default_out="$TMP/${safe}_out.wav"

  section "Output"
  printf "  Output path ${D}[%s]${R}: " "$default_out"
  local ans; read -r ans
  OUTPUT_WAV="${ans:-$default_out}"
}

# ── Playback ──────────────────────────────────────────────────────────────────
offer_playback() {
  command -v ffplay &>/dev/null || return
  echo
  prompt "Play the output? [y/N]"
  local ans; read -r ans
  [[ "${ans,,}" == "y" ]] || return
  info "Playing via ffplay — press ${B}q${R} to stop …"
  ffplay -nodisp -autoexit -loglevel error "$OUTPUT_WAV" 2>/dev/null || true
}

offer_save() {
  echo
  prompt "Save output to another location? [y/N]"
  local ans; read -r ans
  [[ "${ans,,}" == "y" ]] || return
  prompt "Save to:"
  local dest; read -r dest
  [[ -n "$dest" ]] || return
  cp "$OUTPUT_WAV" "$dest"
  ok "Saved → $dest"
}

# ── Single run ────────────────────────────────────────────────────────────────
run_once() {
  pick_plugin
  PLUGIN_NAME="$(plugin_display_name "$SELECTED_PLUGIN")"

  # Show plugin info
  section "$PLUGIN_NAME"
  "$RUNNER" --plugin "$SELECTED_PLUGIN" --list-params 2>/dev/null || true

  # Param overrides?
  echo
  prompt "Customise parameters? [y/N]"
  local ans; read -r ans
  PARAM_FLAGS=()
  [[ "${ans,,}" == "y" ]] && edit_params

  # Signal
  pick_signal

  # Output path
  choose_output

  # Process
  section "Processing"
  "$RUNNER" \
    --plugin "$SELECTED_PLUGIN" \
    --input  "$INPUT_WAV" \
    --output "$OUTPUT_WAV" \
    "${PARAM_FLAGS[@]}"

  echo
  ok "Output: $OUTPUT_WAV"

  offer_playback
  offer_save
}

# ── Main ──────────────────────────────────────────────────────────────────────
main() {
  # Forward any --plugin / --input flags directly (non-interactive mode)
  if [[ $# -gt 0 ]]; then
    build_runner
    "$RUNNER" "$@"
    exit $?
  fi

  build_runner

  while true; do
    run_once

    echo
    prompt "Run another? [Y/n]"
    local again; read -r again
    [[ "${again,,}" == "n" ]] && break
  done

  echo; ok "Done. Goodbye!"; echo
}

main "$@"
