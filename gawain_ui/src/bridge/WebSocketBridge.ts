/// WebSocket bridge — used when the GUI runs inside a native DAW WebView.
///
/// The Rust host (`gawain_gui::bridge`) listens on a local WebSocket port and
/// expects JSON messages matching `GuiToHost`; it responds with `HostToGui`.
import type { GawainBridge, MessageHandler } from './GawainBridge';
import type { GuiToHost, HostToGui } from '../types/schema';

const RECONNECT_DELAY_MS = 1500;
const PING_INTERVAL_MS   = 5000;

export class WebSocketBridge implements GawainBridge {
  private ws: WebSocket | null = null;
  private handlers: MessageHandler[] = [];
  private pingTimer = 0;
  private disposed  = false;
  private _connected = false;

  constructor(private readonly url: string) {
    this.connect();
  }

  get connected(): boolean { return this._connected; }

  send(msg: GuiToHost): void {
    if (this.ws?.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify(msg));
    }
  }

  onMessage(handler: MessageHandler): void {
    this.handlers.push(handler);
  }

  dispose(): void {
    this.disposed = true;
    clearInterval(this.pingTimer);
    this.ws?.close();
  }

  private connect(): void {
    if (this.disposed) return;
    this.ws = new WebSocket(this.url);

    this.ws.onopen = () => {
      this._connected = true;
      // Request full state on (re)connect.
      this.send({ type: 'request_state' });
      this.pingTimer = window.setInterval(() => {
        // Keep the WebView's connection alive; the host echoes pings.
        this.ws?.send('ping');
      }, PING_INTERVAL_MS);
    };

    this.ws.onmessage = (ev: MessageEvent) => {
      if (typeof ev.data !== 'string') return;
      if (ev.data === 'pong') return;
      try {
        const msg: HostToGui = JSON.parse(ev.data);
        this.handlers.forEach(h => h(msg));
      } catch { /* ignore malformed frames */ }
    };

    this.ws.onclose = () => {
      this._connected = false;
      clearInterval(this.pingTimer);
      if (!this.disposed) {
        setTimeout(() => this.connect(), RECONNECT_DELAY_MS);
      }
    };

    this.ws.onerror = () => {
      this.ws?.close();
    };
  }
}
