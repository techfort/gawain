import React from 'react';

interface PanelProps {
  title?:      string;
  width?:      number;
  height?:     number;
  padding?:    number;
  background?: string;
  children:    React.ReactNode;
  flex?:       boolean;
}

export const Panel: React.FC<PanelProps> = ({
  title, width, height, padding = 12, background, children, flex = false,
}) => (
  <div style={{
    display:        'flex',
    flexDirection:  'column',
    gap:            8,
    padding,
    width:          width  ?? (flex ? undefined : 'auto'),
    height:         height ?? '100%',
    flex:           flex ? 1 : undefined,
    background:     background ?? 'rgba(255,255,255,0.025)',
    borderRadius:   6,
    border:         '1px solid rgba(255,255,255,0.07)',
    overflow:       'hidden',
    boxSizing:      'border-box',
  }}>
    {title && (
      <div style={{
        fontSize: 9, fontWeight: 600, letterSpacing: '0.08em',
        textTransform: 'uppercase', color: 'rgba(160,180,200,0.45)',
        borderBottom: '1px solid rgba(255,255,255,0.07)',
        paddingBottom: 6, marginBottom: 2,
      }}>
        {title}
      </div>
    )}
    {children}
  </div>
);

interface SectionProps {
  title:       string;
  collapsible?: boolean;
  children:    React.ReactNode;
}

export const Section: React.FC<SectionProps> = ({ title, children }) => (
  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
    <div style={{
      fontSize: 9, letterSpacing: '0.06em', textTransform: 'uppercase',
      color: 'rgba(140,160,180,0.4)',
      borderBottom: '1px solid rgba(255,255,255,0.05)',
      paddingBottom: 4,
    }}>
      {title}
    </div>
    {children}
  </div>
);

interface RowProps {
  children: React.ReactNode;
  gap?:     number;
  align?:   React.CSSProperties['alignItems'];
}

export const Row: React.FC<RowProps> = ({ children, gap = 10, align = 'center' }) => (
  <div style={{ display: 'flex', flexDirection: 'row', gap, alignItems: align, flexWrap: 'wrap' }}>
    {children}
  </div>
);
