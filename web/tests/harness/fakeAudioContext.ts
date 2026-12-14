// Web Audio stood in for, so that lib/localPlayer makes its route (the element through its gains) in a test: an audio
// context whose clock is the wall's (performance.now), its gains' automation followed as the spec reads it. Import it
// before tests/harness/fakeStream (the player reads whether there is an AudioContext as it loads). `heardGain` says how
// loud the element is heard: its volume times every gain on its route.

type Event = { kind: 'set' | 'linear' | 'exp' | 'target'; time: number; value: number; tc?: number };

class FakeParam {
  private events: Event[] = [];
  private ctx: FakeContext;
  private base = 1;
  constructor(ctx: FakeContext) {
    this.ctx = ctx;
  }
  /** The value at `t` (s, the context's clock). */
  at(t: number): number {
    let v = this.base;
    let from = 0;
    let target: { from: number; start: number; to: number; tc: number } | null = null;
    const now = (x: number) => (target ? target.to + (target.from - target.to) * Math.exp(-(x - target.start) / target.tc) : v);
    for (const e of this.events) {
      if (e.time > t) {
        if (e.kind !== 'linear' && e.kind !== 'exp') break;
        const a = now(from);
        const u = (t - from) / (e.time - from);
        return e.kind === 'linear' ? a + (e.value - a) * u : a * (e.value / a) ** u;
      }
      if (e.kind === 'target') target = { from: now(e.time), start: e.time, to: e.value, tc: e.tc! };
      else {
        target = null;
        v = e.value;
      }
      from = e.time;
    }
    return now(t);
  }
  get value() {
    return this.at(this.ctx.currentTime);
  }
  set value(v: number) {
    this.setValueAtTime(v, this.ctx.currentTime);
  }
  private add(e: Event) {
    if (!Number.isFinite(e.value) || !Number.isFinite(e.time)) throw new TypeError('a value that is not finite');
    this.events.push(e);
    this.events.sort((a, b) => a.time - b.time);
    return this;
  }
  setValueAtTime(value: number, time: number) {
    return this.add({ kind: 'set', time, value });
  }
  linearRampToValueAtTime(value: number, time: number) {
    return this.add({ kind: 'linear', time, value });
  }
  exponentialRampToValueAtTime(value: number, time: number) {
    return this.add({ kind: 'exp', time, value });
  }
  setTargetAtTime(value: number, time: number, tc: number) {
    return this.add({ kind: 'target', time, value, tc });
  }
  setValueCurveAtTime(values: ArrayLike<number>, time: number, duration: number) {
    this.setValueAtTime(values[0], time);
    for (let i = 1; i < values.length; i++) this.linearRampToValueAtTime(values[i], time + (duration * i) / (values.length - 1));
    return this;
  }
  cancelScheduledValues(time: number) {
    this.events = this.events.filter((e) => e.time < time);
    return this;
  }
  cancelAndHoldAtTime(time: number) {
    const v = this.at(time);
    this.cancelScheduledValues(time);
    return this.setValueAtTime(v, time);
  }
}

class FakeNode {
  connect<T>(to: T) {
    return to;
  }
  disconnect() {}
}

class FakeGain extends FakeNode {
  gain: FakeParam;
  constructor(ctx: FakeContext) {
    super();
    this.gain = new FakeParam(ctx);
  }
}

/** Every context made, the latest last. */
const made: FakeContext[] = [];

class FakeContext extends EventTarget {
  state = 'suspended';
  destination = new FakeNode();
  gains: FakeGain[] = [];
  private t0 = performance.now();
  constructor() {
    super();
    made.push(this);
  }
  get currentTime() {
    return (performance.now() - this.t0) / 1000;
  }
  resume() {
    this.state = 'running';
    return Promise.resolve();
  }
  close() {
    this.state = 'closed';
    return Promise.resolve();
  }
  createGain() {
    const g = new FakeGain(this);
    this.gains.push(g);
    return g;
  }
  createMediaElementSource() {
    return new FakeNode();
  }
}

(globalThis as Record<string, unknown>).AudioContext = FakeContext;

/** How loud `element` is heard now: its volume, times every gain of the running route (none: its volume alone). */
export function heardGain(element: { volume: number }): number {
  const ctx = made.findLast((c) => c.state === 'running');
  return element.volume * (ctx ? ctx.gains.reduce((v, g) => v * g.gain.value, 1) : 1);
}
