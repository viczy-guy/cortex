import type { IslandPrefs, SoundFamily } from "./ipc";

/** A notice's color, in the family picked (#259), and "join": one more in a group (#258). */
type Tone = "green" | "atlantis" | "blue" | "amber" | "red" | "pink" | "join";
/** The mascot's reactions to a click (#254). */
type Effect = "happy" | "dizzy" | "angry" | "startle";
/** A bot of yours ended (#313): its own voice, never a notice's. */
type Voice = "bot" | "botSad";
type SoundKind = Tone | Effect | Voice | "opening" | "arrival" | "done" | "vrum";
/**
 * Frequency (Hz), start and duration (s), waveform, peak volume (> 0: an exponential ramp cannot reach 0),
 * for a note that swells, how long it takes to get there (s), and its shape (#259).
 */
type Note = [frequency: number, start: number, duration: number, waveform: OscillatorType, volume: number, attack?: number, shape?: Shape];
/** `to`: the frequency it slides to; `vib`: a tremble (Hz up and down, times a second); `lp`: a low-pass (Hz), less harsh. */
interface Shape {
  to?: number;
  vib?: [depth: number, rate: number];
  lp?: number;
}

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
// The opening's marks (src/splash/timeline.ts): the tools coming in, the mascot's arrival, the bubble.
const RING = 1.4;
const ARRIVAL = 4.9;
const BUBBLE = 6.5;
/** When the parcel opens on the car's roof, after an update (#265; `.arrival.play .lid` in road.css). */
const PARCEL = 1.35;
/** "Aurora" (#192): a low, warm bed that swells as the tools turn (#264), and one long open chord when the mascot arrives. */
const AURORA: Note[] = [
  [73.42, RING, ARRIVAL - RING + 0.4, "triangle", 0.2, 2.2],
  [110, RING, ARRIVAL - RING + 0.4, "triangle", 0.14, 2.5],
  ...twin([146.83, RING + 0.3, ARRIVAL - RING, "sine", 0.1, 2.2]),
  [73.42, ARRIVAL, 2.8, "triangle", 0.34],
  ...twin([146.83, ARRIVAL, 3, "sine", 0.16]),
  [220, ARRIVAL, 3, "sine", 0.13],
  ...twin([293.66, ARRIVAL, 3.2, "sine", 0.1]),
  [440, ARRIVAL, 3.2, "sine", 0.07],
  [880, BUBBLE, 1.6, "sine", 0.04, 0.06],
];

interface Figure {
  rank: number;
  notes: Note[];
  /** A low-pass (Hz) and a limiter, for long notes that sound together; the notices go straight out, as picked. */
  cutoff?: number;
}

const SCREENS: Record<Exclude<SoundKind, Tone | Effect | Voice>, Figure> = {
  // The opening screen (#192), in its own window: nothing else plays there.
  opening: { rank: 0, cutoff: 2400, notes: AURORA },
  // After an update there is no assembly: only the chord, when the parcel opens.
  arrival: { rank: 0, cutoff: 2400, notes: AURORA.filter(([, at]) => at >= ARRIVAL).map(([f, at, ...rest]): Note => [f, at - ARRIVAL + PARCEL, ...rest]) },
  // "Time to work!": the screen goes.
  done: { rank: 0, notes: [[146.83, 0, 0.5, "triangle", 0.3], [220, 0, 0.7, "sine", 0.14]] },
  // Updated, the road's car speeds off (#265): short and low, the prototype's, checked by ear at the end.
  vrum: { rank: 0, notes: [[70, 0, 0.75, "sawtooth", 0.1, 0.03, { to: 190, lp: 520 }], [140, 0.04, 0.6, "triangle", 0.05, 0.03, { to: 380 }]] },
};

// The notices' notes before #259, each played once in "C": "Alerta", three
// notes up; "Toque", two, softer, a request (#131); "Batida", three low and
// a high one; "Sirene"; "Suave", a welcome back rather than a call (#157);
// and, new, "Onda", four notes up, for Atlantis's turquoise (#173).
const ALERTA: Note[] = [[587, 0, 0.16, "triangle", 0.32], [740, 0.16, 0.16, "triangle", 0.32], [988, 0.32, 0.34, "triangle", 0.32]];
const TOQUE: Note[] = [[659, 0, 0.22, "sine", 0.28], [988, 0.2, 0.5, "sine", 0.28]];
const BATIDA: Note[] = [[196, 0, 0.12, "triangle", 0.5], [196, 0.16, 0.12, "triangle", 0.5], [196, 0.32, 0.12, "triangle", 0.5], [1319, 0.5, 0.35, "sine", 0.22]];
const SIRENE: Note[] = [[740, 0, 0.23, "sawtooth", 0.11], [554, 0.25, 0.23, "sawtooth", 0.11]];
const SUAVE: Note[] = [[523.25, 0, 0.34, "sine", 0.14], [783.99, 0.17, 0.75, "sine", 0.12]];
const ONDA: Note[] = [[523.25, 0, 0.16, "sine", 0.24], [659.25, 0.11, 0.16, "sine", 0.24], [783.99, 0.22, 0.16, "sine", 0.24], [1046.5, 0.33, 0.5, "sine", 0.22]];

/** A sine with a light shine. */
const glass = (f: number, at: number, d: number, v: number): Note[] => [[f, at, d, "sine", v, 0.006], [f * 2, at, d * 0.45, "sine", v * 0.2, 0.004]];
/** A short stroke, as on a marimba. */
const mallet = (f: number, at: number, v: number, d = 0.18): Note[] => [[f, at, d, "triangle", v, 0.004], [f * 4, at, 0.04, "sine", v * 0.12, 0.002]];

/**
 * The families picked in Settings (#259), each sound once and under 1 s. In
 * glass and wood one timbre carries every color and the melody says what
 * happened: green goes up; turquoise up with an echo; blue knocks; amber
 * asks (down a little, then up); red goes down, low; pink, two soft
 * touches. In all three, one more in a group is a quiet "tic".
 */
export const FAMILIES: Record<SoundFamily, Record<Tone, Note[]>> = {
  // "A · Vidro": it sounds and fades; the calmest.
  glass: {
    green: [...glass(659.25, 0, 0.22, 0.2), ...glass(830.61, 0.09, 0.22, 0.2), ...glass(987.77, 0.18, 0.6, 0.2)],
    atlantis: [...glass(587.33, 0, 0.25, 0.18), ...glass(880, 0.12, 0.45, 0.18), ...glass(1174.66, 0.42, 0.4, 0.07)],
    blue: [...glass(880, 0, 0.16, 0.18), ...glass(880, 0.15, 0.4, 0.16)],
    amber: [...glass(783.99, 0, 0.16, 0.22), ...glass(587.33, 0.14, 0.16, 0.22), ...glass(1046.5, 0.3, 0.55, 0.22)],
    red: [...glass(493.88, 0, 0.2, 0.24), ...glass(392, 0.17, 0.2, 0.24), ...glass(311.13, 0.34, 0.65, 0.24)],
    pink: [...glass(523.25, 0, 0.3, 0.1), ...glass(783.99, 0.16, 0.6, 0.09)],
    join: glass(1318.51, 0, 0.18, 0.06),
  },
  // "B · Madeira": the shortest.
  wood: {
    green: [...mallet(523.25, 0, 0.3), ...mallet(659.25, 0.08, 0.3), ...mallet(783.99, 0.16, 0.3), ...mallet(1046.5, 0.24, 0.3, 0.35)],
    atlantis: [...mallet(392, 0, 0.28), ...mallet(587.33, 0.1, 0.28), ...mallet(783.99, 0.2, 0.28, 0.3), ...mallet(783.99, 0.5, 0.1, 0.25)],
    blue: [...mallet(440, 0, 0.34, 0.12), ...mallet(440, 0.13, 0.34, 0.14)],
    amber: [...mallet(698.46, 0, 0.3), ...mallet(523.25, 0.12, 0.3), ...mallet(932.33, 0.26, 0.32, 0.4)],
    red: [...mallet(659.25, 0, 0.34), ...mallet(523.25, 0.12, 0.34), ...mallet(440, 0.24, 0.34), ...mallet(329.63, 0.36, 0.36, 0.5)],
    pink: [...mallet(392, 0, 0.16, 0.25), ...mallet(523.25, 0.14, 0.14, 0.4)],
    join: mallet(1046.5, 0, 0.08, 0.1),
  },
  // "C · Hoje, uma vez", the factory one: the notes before, once; the siren twice.
  once: {
    green: ALERTA,
    atlantis: ONDA,
    blue: TOQUE,
    amber: BATIDA,
    red: repeat(SIRENE, 2, 0.5),
    pink: SUAVE,
    join: [[988, 0, 0.12, "sine", 0.1]],
  },
};

/** How urgent: a sound plays over a calmer one, never the reverse. */
const RANK: Record<Tone, number> = { pink: 0, join: 0, green: 1, atlantis: 1.5, blue: 2, amber: 3, red: 4 };

/**
 * The mascot's (#259), under any notice: happy, a "pip" going up; dizzy,
 * "uóóim", down and trembling; angry, "hmpf", two low ones; startled, a "pop".
 */
const EFFECTS: Record<Effect, Note[]> = {
  happy: [[1046.5, 0, 0.09, "sine", 0.05, 0.006, { to: 1568 }]],
  dizzy: [[640, 0, 0.6, "sine", 0.17, 0.03, { to: 280, vib: [30, 9] }], [1280, 0, 0.32, "sine", 0.025, 0.03, { to: 700, vib: [60, 9] }]],
  angry: [[150, 0, 0.13, "sawtooth", 0.2, 0.01, { to: 135, lp: 700 }], [116, 0.17, 0.17, "sawtooth", 0.2, 0.01, { to: 92, lp: 520 }]],
  startle: [[330, 0, 0.08, "sine", 0.15, 0.003, { to: 1250 }]],
};

/** Two short chirps and a question going up, a small robot's; down when it could not. As urgent as a request. */
const VOICES: Record<Voice, Figure> = {
  bot: { rank: 2, notes: [[880, 0, 0.07, "square", 0.05, 0.004, { lp: 2600 }], [1174.66, 0.09, 0.07, "square", 0.05, 0.004, { lp: 2600 }], [1318.51, 0.2, 0.2, "triangle", 0.16, 0.01, { to: 1760 }]] },
  botSad: { rank: 2, notes: [[880, 0, 0.07, "square", 0.05, 0.004, { lp: 2600 }], [659.25, 0.1, 0.24, "triangle", 0.16, 0.01, { to: 440 }]] },
};

const isVoice = (kind: SoundKind): kind is Voice => kind in VOICES;
const isTone = (kind: SoundKind): kind is Tone => kind in RANK;
const isEffect = (kind: SoundKind): kind is Effect => kind in EFFECTS;

/** What Settings → Notices & sounds picked (#259). */
export type SoundPrefs = Pick<IslandPrefs, "sound" | "sound_family" | "sound_volume" | "sound_for" | "quiet_hours">;

let prefs: SoundPrefs = { sound: true, sound_family: "once", sound_volume: 100, sound_for: "all", quiet_hours: false };

/** Each window plays as its prefs say: set again whenever they change. */
export function setSoundPrefs(next: SoundPrefs): void {
  prefs = next;
}

/** The quiet hours (#259): from 19:00 to 9:00. */
export const quietAt = (hour: number): boolean => hour >= 19 || hour < 9;

/**
 * Whether a notice or the mascot is heard (#259): never with the sounds off
 * or in the quiet hours; with "all", everything; with "needs", amber and red
 * only, what needs you; with "none", nothing. `hour`: the local one, 0 to 23.
 */
export function heard(kind: SoundKind, picked: SoundPrefs, hour: number): boolean {
  if (!picked.sound || (picked.quiet_hours && quietAt(hour))) return false;
  return picked.sound_for === "all" || (picked.sound_for === "needs" && (kind === "amber" || kind === "red"));
}

/** Whether `kind` is heard now, as the prefs stand: a sound muted now is not tried again later. */
export const hears = (kind: SoundKind): boolean => prefs.sound_volume > 0 && heard(kind, prefs, new Date().getHours());

/** An urgent reminder (#307): in the quiet hours too, when `atNight`; never with the sounds off. */
export const playUrgent = (atNight: boolean): boolean => playSound("red", atNight && heard("red", { ...prefs, quiet_hours: false }, 0));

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
 * `force`: a sample the user asked for, or the opening's own (it has its
 * switch): it plays over anything, even with the sounds off; the volume
 * still counts. `false` when it did not play: not heard now, a sound as
 * urgent or more is playing, or there is no audio.
 */
export function playSound(kind: SoundKind, force = false): boolean {
  if (force ? prefs.sound_volume <= 0 : !hears(kind)) return false;
  const { rank, notes, cutoff } = isTone(kind) ? { rank: RANK[kind], notes: FAMILIES[prefs.sound_family][kind] } : isEffect(kind) ? { rank: -1, notes: EFFECTS[kind] } : isVoice(kind) ? VOICES[kind] : SCREENS[kind];
  // The mascot's sounds rank below every notice; one of them replaces another.
  if (!force && active && active.rank >= rank && !(rank < 0 && active.rank < 0)) return false;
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
    const level = context.createGain();
    level.gain.value = prefs.sound_volume / 100;
    level.connect(context.destination);
    let out: AudioNode = level;
    if (cutoff) {
      const limiter = context.createDynamicsCompressor();
      limiter.connect(out);
      const filter = context.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = cutoff;
      filter.connect(limiter);
      out = filter;
    }
    for (const [frequency, at, duration, waveform, volume, attack = 0.015, shape = {}] of notes) {
      const t = start + at;
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      oscillator.type = waveform;
      oscillator.frequency.value = frequency;
      if (shape.to) {
        oscillator.frequency.setValueAtTime(frequency, t);
        oscillator.frequency.exponentialRampToValueAtTime(shape.to, t + duration);
      }
      if (shape.vib) {
        const [depth, rate] = shape.vib;
        const tremble = context.createOscillator();
        const swing = context.createGain();
        tremble.frequency.value = rate;
        swing.gain.value = depth;
        tremble.connect(swing).connect(oscillator.frequency);
        tremble.start(t);
        tremble.stop(t + duration + 0.05);
      }
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(volume, t + attack);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + duration);
      let source: AudioNode = oscillator;
      if (shape.lp) {
        const soft = context.createBiquadFilter();
        soft.type = "lowpass";
        soft.frequency.value = shape.lp;
        source = oscillator.connect(soft);
      }
      source.connect(gain).connect(out);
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
