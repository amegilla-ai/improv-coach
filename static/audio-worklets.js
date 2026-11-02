// AudioWorklet processors. `sampleRate` is the AudioContext rate (usually 48000).

// Mic -> 16 kHz mono Int16 frames for the server (512 samples = 32 ms per message).
class CaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.step = sampleRate / 16000; // input samples per output sample
    this.pos = 0;                   // fractional read position into the current block
    this.prev = 0;                  // last input sample of the previous block
    this.lp = 0;                    // one-pole low-pass state (anti-aliasing before decimation)
    this.alpha = Math.min(1, (2 * Math.PI * 7000) / sampleRate);
    this.out = new Int16Array(512);
    this.n = 0;
    this.levelAcc = 0;
    this.levelN = 0;
  }

  process(inputs) {
    const input = inputs[0] && inputs[0][0];
    if (!input) return true;
    // low-pass in place on a copy so we can interpolate across the block boundary
    const x = new Float32Array(input.length + 1);
    x[0] = this.prev;
    for (let i = 0; i < input.length; i++) {
      this.lp += this.alpha * (input[i] - this.lp);
      x[i + 1] = this.lp;
      this.levelAcc += input[i] * input[i];
    }
    this.levelN += input.length;
    this.prev = x[input.length];
    // x[0] is the previous block's last sample, so positions run from 0 to input.length
    while (this.pos < input.length) {
      const i = Math.floor(this.pos);
      const f = this.pos - i;
      const s = x[i] * (1 - f) + x[i + 1] * f;
      this.out[this.n++] = Math.max(-32768, Math.min(32767, Math.round(s * 32767)));
      if (this.n === this.out.length) {
        this.port.postMessage({ pcm: this.out.buffer }, [this.out.buffer]);
        this.out = new Int16Array(512);
        this.n = 0;
      }
      this.pos += this.step;
    }
    this.pos -= input.length;
    if (this.levelN >= sampleRate / 20) {
      this.port.postMessage({ level: Math.sqrt(this.levelAcc / this.levelN) });
      this.levelAcc = 0;
      this.levelN = 0;
    }
    return true;
  }
}

// 24 kHz Int16 partner audio -> speakers, with a flush for barge-in.
class PlaybackProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.step = 24000 / sampleRate; // source samples per output sample
    this.queue = [];                // Float32Array chunks at 24 kHz
    this.chunk = null;
    this.pos = 0;
    this.last = 0;
    this.playing = false;
    this.idleFrames = 0;
    this.port.onmessage = (e) => {
      if (e.data === 'flush') {
        this.queue = [];
        this.chunk = null;
        this.pos = 0;
        return;
      }
      const pcm = new Int16Array(e.data);
      const f = new Float32Array(pcm.length);
      for (let i = 0; i < pcm.length; i++) f[i] = pcm[i] / 32768;
      this.queue.push(f);
    };
  }

  nextSample() {
    while (!this.chunk || this.pos >= this.chunk.length - 1) {
      if (this.chunk && this.chunk.length) this.last = this.chunk[this.chunk.length - 1];
      if (!this.queue.length) return null;
      const next = this.queue.shift();
      // keep continuity: prepend the previous chunk's last sample for interpolation
      const joined = new Float32Array(next.length + 1);
      joined[0] = this.last;
      joined.set(next, 1);
      this.pos = this.chunk ? this.pos - (this.chunk.length - 1) : 0;
      this.chunk = joined;
    }
    const i = Math.floor(this.pos);
    const f = this.pos - i;
    const s = this.chunk[i] * (1 - f) + this.chunk[i + 1] * f;
    this.pos += this.step;
    return s;
  }

  process(_inputs, outputs) {
    const out = outputs[0][0];
    let produced = false;
    for (let i = 0; i < out.length; i++) {
      const s = this.nextSample();
      if (s === null) {
        out[i] = 0;
      } else {
        out[i] = s;
        produced = true;
      }
    }
    for (let c = 1; c < outputs[0].length; c++) outputs[0][c].set(out);
    if (produced) {
      this.idleFrames = 0;
      if (!this.playing) {
        this.playing = true;
        this.port.postMessage({ playing: true });
      }
    } else if (this.playing && ++this.idleFrames > sampleRate / 128 / 4) {
      // ~250 ms of nothing queued: playback has finished
      this.playing = false;
      this.chunk = null;
      this.port.postMessage({ playing: false });
    }
    return true;
  }
}

registerProcessor('capture', CaptureProcessor);
registerProcessor('playback', PlaybackProcessor);
