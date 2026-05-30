/// Recursive renderer for the `LayoutSchema` tree received from the Rust host.
///
/// Each `LayoutSchema` node maps 1-to-1 to a React component or a structural
/// div.  Controls receive their current value and onChange from `GawainState`.
import React from 'react';
import type { LayoutSchema } from '../types/schema';
import type { GawainState }  from '../hooks/useGawainState';
import type { AnalysisSnapshot } from '../hooks/useAnalysisData';

import { Knob }            from '../components/controls/Knob';
import { Slider }          from '../components/controls/Slider';
import { Toggle }          from '../components/controls/Toggle';
import { XYPad }           from '../components/controls/XYPad';
import { DigitDisplay }    from '../components/displays/DigitDisplay';
import { AnalogGauge }     from '../components/displays/AnalogGauge';
import { LevelMeter }      from '../components/displays/LevelMeter';
import { SpectrumAnalyser } from '../components/visualisations/SpectrumAnalyser';
import { Waveform }        from '../components/visualisations/Waveform';
import { Panel, Section, Row } from './Panel';

interface LayoutProps {
  node:     LayoutSchema;
  state:    GawainState;
  analysis: AnalysisSnapshot;
}

export const GawainLayout: React.FC<LayoutProps> = ({ node, state, analysis }) => {
  const { params, setParam, beginGesture, endGesture } = state;
  const n = node;

  switch (n.kind) {
    // ── Structural ──────────────────────────────────────────────────────────
    case 'split':
      return (
        <div style={{
          display: 'flex',
          flexDirection: n.direction === 'horizontal' ? 'row' : 'column',
          gap: 6, width: '100%', height: '100%',
        }}>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </div>
      );

    case 'grid':
      return (
        <div style={{
          display: 'grid',
          gridTemplateColumns: `repeat(${n.cols}, 1fr)`,
          gridTemplateRows:    `repeat(${n.rows}, 1fr)`,
          gap: 6, width: '100%', height: '100%',
        }}>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </div>
      );

    case 'panel':
      return (
        <Panel title={n.title} width={n.width} height={n.height} padding={n.padding} flex={!n.width}>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </Panel>
      );

    case 'section':
      return (
        <Section title={n.title} collapsible={n.collapsible}>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </Section>
      );

    case 'row':
      return (
        <Row>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </Row>
      );

    case 'stack':
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          {n.children.map((c, i) => (
            <GawainLayout key={i} node={c} state={state} analysis={analysis} />
          ))}
        </div>
      );

    // ── Controls ─────────────────────────────────────────────────────────────
    case 'knob': {
      const ps = params[n.param];
      return (
        <Knob
          paramId={n.param}
          value={ps?.normalised ?? 0.5}
          label={n.label}
          displayValue={ps?.formatted}
          color={n.color}
          size={n.size as 'small' | 'medium' | 'large' | undefined}
          stepped={n.stepped}
          onBeginGesture={beginGesture}
          onEndGesture={endGesture}
          onChange={setParam}
        />
      );
    }

    case 'slider': {
      const ps = params[n.param];
      return (
        <Slider
          paramId={n.param}
          value={ps?.normalised ?? 0.5}
          label={n.label}
          displayValue={ps?.formatted}
          orientation={n.orientation as 'horizontal' | 'vertical' | undefined}
          color={n.color}
          onBeginGesture={beginGesture}
          onEndGesture={endGesture}
          onChange={setParam}
        />
      );
    }

    case 'toggle': {
      const ps = params[n.param];
      return (
        <Toggle
          paramId={n.param}
          value={ps?.normalised ?? 0}
          label={n.label}
          color={n.color}
          style={n.style as 'switch' | 'button' | 'led' | undefined}
          onChange={setParam}
        />
      );
    }

    case 'xy_pad': {
      const px = params[n.param_x];
      const py = params[n.param_y];
      return (
        <XYPad
          paramIdX={n.param_x}
          paramIdY={n.param_y}
          valueX={px?.normalised ?? 0.5}
          valueY={py?.normalised ?? 0.5}
          labelX={n.label_x}
          labelY={n.label_y}
          size={n.size}
          onBeginGesture={beginGesture}
          onEndGesture={endGesture}
          onChange={(idX, vX, idY, vY) => {
            setParam(idX, vX);
            setParam(idY, vY);
          }}
        />
      );
    }

    case 'radio': {
      const ps = params[n.param];
      const idx = Math.round((ps?.normalised ?? 0) * (n.options.length - 1));
      return (
        <div style={{ display: 'flex', flexDirection: 'row', gap: 4, flexWrap: 'wrap' }}>
          {n.options.map((opt, i) => (
            <button key={opt}
              onClick={() => setParam(n.param, n.options.length > 1 ? i / (n.options.length - 1) : 0)}
              style={{
                padding: '3px 9px', borderRadius: 4, fontSize: 10, letterSpacing: '0.04em',
                textTransform: 'uppercase', cursor: 'pointer',
                background: i === idx ? 'rgba(78,205,196,0.2)' : 'transparent',
                border: `1px solid ${i === idx ? '#4ecdc4' : 'rgba(255,255,255,0.15)'}`,
                color: i === idx ? '#4ecdc4' : 'rgba(170,190,210,0.5)',
                transition: 'all 0.12s',
              }}
            >{opt}</button>
          ))}
        </div>
      );
    }

    // ── Displays ──────────────────────────────────────────────────────────────
    case 'digit_display': {
      const ps = n.param ? params[n.param] : null;
      return (
        <DigitDisplay
          value={ps?.raw ?? 0}
          label={n.label}
          unit={n.unit}
          digits={n.digits}
          decimal={n.decimal}
          style={n.style as 'led' | 'lcd' | 'plain'}
        />
      );
    }

    case 'analog_gauge': {
      const ps = n.param ? params[n.param] : null;
      return (
        <AnalogGauge
          value={ps?.normalised ?? 0}
          label={n.label}
          style={n.style as 'arc' | 'needle' | 'bar'}
          segments={n.segments}
          size={n.size}
        />
      );
    }

    case 'level_meter':
      return (
        <LevelMeter
          levelL={analysis.levelL}
          levelR={analysis.levelR}
          peakL={analysis.peakL}
          peakR={analysis.peakR}
          channels={n.channels}
          peakHold={n.peak_hold}
          width={n.width}
          height={n.height}
        />
      );

    // ── Visualisations ────────────────────────────────────────────────────────
    case 'spectrum_analyser':
      return (
        <SpectrumAnalyser
          fft={analysis.fft}
          height={n.height}
          minDb={n.min_db}
          maxDb={n.max_db}
          smoothing={n.smoothing}
          fill={n.fill}
          colorScheme={n.color_scheme}
          showPeaks={n.show_peaks}
          showGrid={n.show_grid}
        />
      );

    case 'waveform':
      return (
        <Waveform
          wave={analysis.wave}
          height={n.height}
          fill={n.fill}
          trigger={n.trigger as 'free' | 'rising_edge' | 'falling_edge'}
        />
      );

    default:
      return null;
  }
};
