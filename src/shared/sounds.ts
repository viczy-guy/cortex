type SoundKind = "green" | "atlantis" | "blue" | "amber" | "red" | "pink" | "opening" | "arrival" | "done" | "swap";
/**
 * Frequency (Hz), start and duration (s), waveform, peak volume (> 0: an exponential ramp cannot reach 0)
 * and, for a note that swells, how long it takes to get there (s).
 */
type Note = [frequency: number, start: number, duration: number, waveform: OscillatorType, volume: number, attack?: number];

/**
 * The maintainer picked these by ear: notes, volumes and envelope are a
 * product decision, changed only with him. `repeat` plays the figure `times`
 * times, `every` seconds apart.
 */
const repeat = (notes: Note[], times: number, every: number): Note[] =>
  Array.from({ length: times }, (_, i) => notes.map(([f, at, ...rest]): Note => [f, at + i * every, ...rest])).flat();

/** The same note twice, a hair apart: it widens a long one. */
const twin = ([frequency, at, duration, waveform, volume, attack]: Note): Note[] =>
  [[frequency, at, duration, waveform, volume, attack], [frequency * 1.004, at, duration, waveform, volume * 0.7, attack]];
// The opening's marks (src/splash/splash.css): the zoom, the mascot's arrival, the bubble.
const ZOOM = 1.4;
const ARRIVAL = 4.9;
const BUBBLE = 6.5;
/** When the mascot springs out of the parcel, after an update. */
const PARCEL = 1.35;
/** "Aurora" (#192): a low, warm bed that swells along the flight, and one long open chord when the mascot arrives. */
const AURORA: Note[] = [
  [73.42, ZOOM, ARRIVAL - ZOOM + 0.4, "triangle", 0.2, 2.2],
  [110, ZOOM, ARRIVAL - ZOOM + 0.4, "triangle", 0.14, 2.5],
  ...twin([146.83, ZOOM + 0.3, ARRIVAL - ZOOM, "sine", 0.1, 2.2]),
  [73.42, ARRIVAL, 2.8, "triangle", 0.34],
  ...twin([146.83, ARRIVAL, 3, "sine", 0.16]),
  [220, ARRIVAL, 3, "sine", 0.13],
  ...twin([293.66, ARRIVAL, 3.2, "sine", 0.1]),
  [440, ARRIVAL, 3.2, "sine", 0.07],
  [880, BUBBLE, 1.6, "sine", 0.04, 0.06],
];

/** `cutoff`: a low-pass (Hz) and a limiter, for long notes that sound together; the notices go straight out, as picked. */
const SOUNDS: Record<SoundKind, { rank: number; notes: Note[]; cutoff?: number }> = {
  // The opening screen (#192), in its own window: nothing else plays there.
  opening: { rank: 0, cutoff: 2400, notes: AURORA },
  // After an update there is no flight: only the chord, when the mascot springs out.
  arrival: { rank: 0, cutoff: 2400, notes: AURORA.filter(([, at]) => at >= ARRIVAL).map(([f, at, ...rest]): Note => [f, at - ARRIVAL + PARCEL, ...rest]) },
  // "Time to work!": the screen goes.
  done: { rank: 0, notes: [[146.83, 0, 0.5, "triangle", 0.3], [220, 0, 0.7, "sine", 0.14]] },
  // Another mascot comes forward.
  swap: { rank: 0, notes: [[196, 0, 0.28, "triangle", 0.22]] },
  // "Suave", once (#157): two notes up, low and short, a welcome back rather
  // than a call; any other sound plays over it.
  pink: {
    rank: 0,
    notes: [[523.25, 0, 0.34, "sine", 0.14], [783.99, 0.17, 0.75, "sine", 0.12]],
  },
  // "Alerta", twice.
  green: {
    rank: 1,
    notes: repeat([[587, 0, 0.16, "triangle", 0.32], [740, 0.16, 0.16, "triangle", 0.32], [988, 0.32, 0.34, "triangle", 0.32]], 2, 0.95),
  },
  // Atlantis's turquoise (#173): "Alerta" as before, until the maintainer
  // picks its own by ear (Onda, Gota or Sino).
  atlantis: {
    rank: 1.5,
    notes: repeat([[587, 0, 0.16, "triangle", 0.32], [740, 0.16, 0.16, "triangle", 0.32], [988, 0.32, 0.34, "triangle", 0.32]], 2, 0.95),
  },
  // "Toque", twice: two notes up, softer than the alert; a request, not an emergency (#131).
  blue: {
    rank: 2,
    notes: repeat([[659, 0, 0.22, "sine", 0.28], [988, 0.2, 0.5, "sine", 0.28]], 2, 0.85),
  },
  // "Batida", twice.
  amber: {
    rank: 3,
    notes: repeat([[196, 0, 0.12, "triangle", 0.5], [196, 0.16, 0.12, "triangle", 0.5], [196, 0.32, 0.12, "triangle", 0.5], [1319, 0.5, 0.35, "sine", 0.22]], 2, 1.05),
  },
  // "Sirene", once (the pair four times).
  red: {
    rank: 4,
    notes: repeat([[740, 0, 0.23, "sawtooth", 0.11], [554, 0.25, 0.23, "sawtooth", 0.11]], 4, 0.5),
  },
};

let active: { context: AudioContext; rank: number; timer?: number } | undefined;

/** Cut what is playing: the opening, skipped by a click. */
export function stopSound(): void {
  stop();
}

function stop(): void {
  if (!active) return;
  const { context, timer } = active;
  active = undefined;
  window.clearTimeout(timer);
  try {
    void context.close().catch(() => { /* Audio is optional. */ });
  } catch {
    // Some webviews cannot open or close an audio device.
  }
}

/**
 * `force`: a sample the user asked for plays over anything. `false` when it
 * did not play: a sound as urgent or more is playing, or there is no audio.
 */
export function playSound(kind: SoundKind, force = false): boolean {
  const { rank, notes, cutoff } = SOUNDS[kind];
  if (!force && active && active.rank >= rank) return false;
  stop();

  try {
    const context = new AudioContext();
    // Some webviews start a context suspended; resuming is free where allowed.
    void context.resume().catch(() => { /* Audio is optional. */ });
    active = { context, rank };
    const done = (): void => { if (active?.context === context) stop(); };
    let last: OscillatorNode | undefined;
    let end = 0;
    // One clock reading for the whole figure, a little ahead: a ramp that
    // starts in the past loses the first note's attack.
    const start = context.currentTime + 0.01;
    let out: AudioNode = context.destination;
    if (cutoff) {
      const limiter = context.createDynamicsCompressor();
      limiter.connect(out);
      const filter = context.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = cutoff;
      filter.connect(limiter);
      out = filter;
    }
    for (const [frequency, at, duration, waveform, volume, attack = 0.015] of notes) {
      const t = start + at;
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      oscillator.type = waveform;
      oscillator.frequency.value = frequency;
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(volume, t + attack);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + duration);
      oscillator.connect(gain).connect(out);
      oscillator.start(t);
      oscillator.stop(t + duration + 0.05);
      if (at + duration >= end) {
        end = at + duration;
        last = oscillator;
      }
    }
    // One context per sound, closed after its last note: an open one keeps
    // an audio thread running, and Cortex must use no CPU at rest.
    if (last) last.onended = done;
    // A suspended context may never dispatch an oscillator's ended event. The
    // page clock is not the audio clock: a context that started late is
    // still playing, so wait for what is left of it.
    const endsAt = start + end + 0.05;
    const fallback = (): void => {
      if (active?.context !== context) return;
      const left = endsAt - context.currentTime;
      if (context.state === "running" && left > 0) active.timer = window.setTimeout(fallback, left * 1000 + 100);
      else stop();
    };
    active.timer = window.setTimeout(fallback, (end + 0.05) * 1000 + 100);
    return true;
  } catch {
    stop();
    return false;
  }
}
