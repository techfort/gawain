/// Central state hook — owns the bridge connection and parameter map.
import { useCallback, useEffect, useRef, useState } from 'react';
import type { GawainBridge } from '../bridge/GawainBridge';
import type { GuiSchema, HostToGui, ParamSchema } from '../types/schema';
import { denormalize, formatValue } from '../types/schema';

export interface ParamState {
  schema:    ParamSchema;
  normalised: number;       // 0 – 1
  raw:        number;       // in param units
  formatted:  string;       // display string
}

export interface GawainState {
  schema:        GuiSchema | null;
  params:        Record<string, ParamState>;
  connected:     boolean;
  setParam:      (id: string, normalised: number) => void;
  beginGesture:  (id: string) => void;
  endGesture:    (id: string) => void;
  resetParam:    (id: string) => void;
}

export function useGawainState(bridge: GawainBridge): GawainState {
  const [schema,    setSchema]    = useState<GuiSchema | null>(null);
  const [params,    setParams]    = useState<Record<string, ParamState>>({});
  const [connected, setConnected] = useState(bridge.connected);
  const bridgeRef = useRef(bridge);
  bridgeRef.current = bridge;

  // ── Inbound messages ────────────────────────────────────────────────────

  useEffect(() => {
    const handle = (msg: HostToGui) => {
      switch (msg.type) {
        case 'schema': {
          const s = msg.schema;
          setSchema(s);
          // Initialise all params from schema defaults.
          const initial: Record<string, ParamState> = {};
          for (const p of s.params) {
            const norm = normalizeWithSchema(p.default, p);
            initial[p.id] = makeState(p, norm);
          }
          setParams(initial);
          setConnected(true);
          break;
        }
        case 'state_snapshot': {
          setParams(prev => {
            const next = { ...prev };
            for (const snap of msg.params) {
              const ps = next[snap.param_id];
              if (ps) next[snap.param_id] = makeState(ps.schema, snap.value);
            }
            return next;
          });
          break;
        }
        case 'param_update': {
          setParams(prev => {
            const ps = prev[msg.param_id];
            if (!ps) return prev;
            return { ...prev, [msg.param_id]: makeState(ps.schema, msg.value) };
          });
          break;
        }
      }
    };

    bridge.onMessage(handle);
    setConnected(bridge.connected);

    const pollId = setInterval(() => setConnected(bridge.connected), 1000);
    return () => clearInterval(pollId);
  }, [bridge]);

  // ── Outbound control ────────────────────────────────────────────────────

  const setParam = useCallback((id: string, normalised: number) => {
    bridgeRef.current.send({ type: 'param_change', param_id: id, value: normalised });
    setParams(prev => {
      const ps = prev[id];
      if (!ps) return prev;
      return { ...prev, [id]: makeState(ps.schema, normalised) };
    });
  }, []);

  const beginGesture = useCallback((id: string) => {
    bridgeRef.current.send({ type: 'begin_gesture', param_id: id });
  }, []);

  const endGesture = useCallback((id: string) => {
    bridgeRef.current.send({ type: 'end_gesture', param_id: id });
  }, []);

  const resetParam = useCallback((id: string) => {
    bridgeRef.current.send({ type: 'reset_param', param_id: id });
  }, []);

  return { schema, params, connected, setParam, beginGesture, endGesture, resetParam };
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function makeState(schema: ParamSchema, normalised: number): ParamState {
  const n   = Math.max(0, Math.min(1, normalised));
  const raw = denormalize(n, schema);
  return { schema, normalised: n, raw, formatted: formatValue(raw, schema) };
}

function normalizeWithSchema(raw: number, schema: ParamSchema): number {
  const { min, max } = schema;
  return Math.max(0, Math.min(1, (raw - min) / Math.max(max - min, 1e-10)));
}
