import React, { useMemo } from 'react';
import { createBridge } from './bridge/GawainBridge';
import { useGawainState } from './hooks/useGawainState';
import { useAnalysisData } from './hooks/useAnalysisData';
import { GawainLayout } from './layout/GawainLayout';

export const App: React.FC = () => {
  const bridge   = useMemo(() => createBridge(), []);
  const state    = useGawainState(bridge);
  const analysis = useAnalysisData(null); // null = mock data in dev

  const { schema } = state;

  if (!schema) {
    return (
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        width: '100%', height: '100%', color: 'rgba(160,180,200,0.4)', fontSize: 12,
      }}>
        Connecting…
      </div>
    );
  }

  // Apply theme from schema to CSS custom properties.
  const { theme, size } = schema;

  return (
    <div
      style={{
        '--gw-accent':     theme.accent,
        '--gw-bg':         theme.background,
        '--gw-surface':    theme.surface,
        '--gw-text':       theme.text,
        '--gw-text-dim':   theme.text_dim,
        width:             size[0],
        height:            size[1],
        background:        theme.background,
        color:             theme.text,
        overflow:          'hidden',
        fontFamily:        'system-ui, sans-serif',
        fontSize:          12,
      } as React.CSSProperties}
    >
      <GawainLayout node={schema.layout} state={state} analysis={analysis} />
    </div>
  );
};
