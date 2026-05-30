import React, { useCallback } from 'react';

interface ToggleProps {
  paramId:  string;
  value:    number;     // 0 = off, 1 = on (normalised)
  label?:   string;
  color?:   string;
  style?:   'switch' | 'button' | 'led';
  disabled?: boolean;
  onChange: (id: string, value: number) => void;
}

export const Toggle: React.FC<ToggleProps> = ({
  paramId, value, label, color = '#4ecdc4',
  style = 'switch', disabled = false, onChange,
}) => {
  const isOn   = value > 0.5;
  const toggle = useCallback(() => {
    if (!disabled) onChange(paramId, isOn ? 0 : 1);
  }, [disabled, paramId, isOn, onChange]);

  if (style === 'led') return <LedToggle {...{ paramId, isOn, label, color, disabled, toggle }} />;
  if (style === 'button') return <ButtonToggle {...{ paramId, isOn, label, color, disabled, toggle }} />;
  return <SwitchToggle {...{ isOn, label, color, disabled, toggle }} />;
};

// ── Switch style ──────────────────────────────────────────────────────────────

function SwitchToggle({ isOn, label, color, disabled, toggle }: {
  isOn: boolean; label?: string; color: string; disabled: boolean; toggle: () => void;
}) {
  const W = 36; const H = 20; const r = H / 2;
  const thumbX = isOn ? W - r : r;
  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8,
                  cursor: disabled ? 'default' : 'pointer', userSelect: 'none',
                  opacity: disabled ? 0.35 : 1 }}
         onClick={toggle}
         role="switch" aria-checked={isOn}
    >
      <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`}>
        <rect x={0} y={0} width={W} height={H} rx={r}
              fill={isOn ? color : 'rgba(255,255,255,0.12)'}
              style={{ transition: 'fill 0.15s' }} />
        <circle cx={thumbX} cy={r} r={r - 2}
                fill="white"
                style={{ transition: 'cx 0.15s', filter: isOn ? `drop-shadow(0 0 4px ${color})` : 'none' }} />
      </svg>
      {label && (
        <span style={{ fontSize: 11, color: isOn ? 'rgba(220,240,255,0.85)' : 'rgba(170,190,210,0.5)',
                       textTransform: 'uppercase', letterSpacing: '0.04em',
                       transition: 'color 0.15s' }}>
          {label}
        </span>
      )}
    </div>
  );
}

// ── LED style ─────────────────────────────────────────────────────────────────

function LedToggle({ isOn, label, color, disabled, toggle }: {
  isOn: boolean; label?: string; color: string; disabled: boolean; toggle: () => void;
}) {
  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6,
                  cursor: disabled ? 'default' : 'pointer', userSelect: 'none',
                  opacity: disabled ? 0.35 : 1 }}
         onClick={toggle}
         role="switch" aria-checked={isOn}
    >
      <svg width={14} height={14} viewBox="0 0 14 14">
        <circle cx={7} cy={7} r={6} fill={isOn ? color : 'rgba(255,255,255,0.08)'}
                stroke={isOn ? color : 'rgba(255,255,255,0.15)'} strokeWidth={1}
                style={{ filter: isOn ? `drop-shadow(0 0 5px ${color})` : 'none',
                         transition: 'all 0.12s' }} />
        {isOn && <circle cx={7} cy={7} r={3} fill="rgba(255,255,255,0.6)" />}
      </svg>
      {label && (
        <span style={{ fontSize: 11, color: isOn ? 'rgba(220,240,255,0.85)' : 'rgba(150,170,190,0.45)',
                       textTransform: 'uppercase', letterSpacing: '0.04em' }}>
          {label}
        </span>
      )}
    </div>
  );
}

// ── Button style ──────────────────────────────────────────────────────────────

function ButtonToggle({ isOn, label, color, disabled, toggle }: {
  isOn: boolean; label?: string; color: string; disabled: boolean; toggle: () => void;
}) {
  return (
    <button
      onClick={toggle}
      disabled={disabled}
      style={{
        padding: '4px 10px',
        borderRadius: 4,
        border: `1px solid ${isOn ? color : 'rgba(255,255,255,0.15)'}`,
        background: isOn ? color + '22' : 'transparent',
        color: isOn ? color : 'rgba(170,190,210,0.55)',
        fontSize: 11, letterSpacing: '0.04em',
        textTransform: 'uppercase',
        cursor: disabled ? 'default' : 'pointer',
        transition: 'all 0.15s',
        userSelect: 'none',
      }}
      role="switch" aria-checked={isOn}
    >
      {label ?? (isOn ? 'ON' : 'OFF')}
    </button>
  );
}
