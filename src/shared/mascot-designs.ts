/**
 * The mascots' drawings (#193): a few shapes each on a 40×24 grid, and which
 * of them make the face (#254). Data only, no DOM: `scripts/check-mascots.mjs`
 * reads it. Must match `MASCOTS` in `cortex-core/src/prefs.rs`.
 */

export const MASCOTS = [
  "sticker", "bandana", "bolt", "ferret", "pixel", "neon", "cursor", "monogram", "firefly",
  "eyes", "lens", "owl", "cat", "ghost", "robot", "mustache", "penguin", "skull", "ninja", "bunny", "samurai", "none",
] as const;
export type Mascot = (typeof MASCOTS)[number];

/**
 * `f` filled, `s` stroked, `t` thinly stroked, `h` a hole, `k` a line in the hole's color,
 * `c` in the colors its own attributes give, `g` a white glint on a pixel eye.
 */
export type Shape = ["f" | "s" | "t" | "h" | "k" | "c" | "g", "rect" | "circle" | "ellipse" | "path", Record<string, string | number>];

/** A part that moves on its own (#145): eyebrows, the mustache, ears, the bun. */
export type Part = "brow" | "stache" | "ear-l" | "ear-r" | "knot";

export interface Design {
  shapes: Shape[];
  /** The shapes that follow the mouse (consecutive indexes); without them the whole head turns. */
  look?: number[];
  /** The shapes that close when the eyes do. */
  lids?: number[];
  /** Drawn in place of the lids when the eyes close or smile. */
  closed?: Shape[];
  happy?: Shape[];
  /** Consecutive shapes of one part move as one group (an ear with its inner ear). */
  parts?: Record<number, Part>;
  /** Pixel art: the eyes move a whole pixel at a time. */
  pixel?: true;
  /** How far the eyes go, in grid units across and down. */
  reach?: [number, number];
  /** How much of the eyes' move down the eyebrows take (all of it by default); across and up, all. */
  browDown?: number;
  /** Degrees the whole drawing leans: a sticker, stuck on a little crooked. */
  tilt?: number;
  /** Shapes of the face besides the eyes and the parts on it (#254): a beak, glasses, a mask's slit. */
  face?: number[];
}

const r = (x: number, y: number, width: number, height: number, rx: number): Record<string, number> => ({ x, y, width, height, rx });
const c = (cx: number, cy: number, radius: number): Record<string, number> => ({ cx, cy, r: radius });

// From `tokens.css`: `var()` is read in an SVG presentation attribute as in a style.
const WHITE = "var(--mascot-white)";
// A face drawn in white: a light page darkens it (`--mascot-paper`); the island, always dark, never sets it.
const PAPER = "var(--mascot-paper, var(--mascot-white))";
const BANDANA = "var(--mascot-bandana)";
/** The sticker's body, filled and then outlined: the bandana goes between the two. */
const STICKER_FILL: Shape = ["c", "rect", { ...r(12.3, 1.2, 15.4, 21.6, 7.7), fill: "var(--mascot-body)" }];
const STICKER_EDGE: Shape = ["c", "rect", { ...r(12.3, 1.2, 15.4, 21.6, 7.7), fill: "none", stroke: WHITE, "stroke-width": 1.7 }];
const STICKER_EYES: Shape[] = [["f", "rect", r(15.9, 9.9, 2.9, 7.5, 1.45)], ["f", "rect", r(21.2, 9.9, 2.9, 7.5, 1.45)]];
const crisp = (x: number, y: number, width: number, height: number): Record<string, string | number> => ({ x, y, width, height, "shape-rendering": "crispEdges" });

export const DESIGNS: Record<Exclude<Mascot, "none">, Design> = {
  sticker: { shapes: [STICKER_FILL, STICKER_EDGE, ...STICKER_EYES], look: [2, 3], lids: [2, 3], reach: [1.4, 1.1], tilt: -8 },
  bandana: {
    shapes: [
      ["c", "path", { d: "M27.4 5.9l5.6-2.1M27.4 7.2l4.5 3.5", fill: "none", stroke: BANDANA, "stroke-width": 2.3, "stroke-linecap": "round" }],
      STICKER_FILL,
      ["c", "path", { d: "M13.6 6.5h12.8", fill: "none", stroke: BANDANA, "stroke-width": 2.9 }],
      STICKER_EDGE,
      ...STICKER_EYES,
    ],
    look: [4, 5],
    lids: [4, 5],
    reach: [1.4, 1.1],
    tilt: -8,
  },
  // The bolt slides in the island's color; the keeper it locks into stays steel.
  bolt: {
    shapes: [
      // Its top stays under the sleeping "z".
      ["c", "rect", { ...r(33.3, 6, 5.3, 13.4, 2), fill: "var(--mascot-steel)" }],
      ["f", "rect", r(8, 1.3, 5.3, 9.3, 2.65)],
      ["f", "rect", r(4, 6.7, 29.3, 12, 6)],
      ["h", "rect", r(17.3, 9.4, 2.7, 6.6, 1.35)],
      ["h", "rect", r(24, 9.4, 2.7, 6.6, 1.35)],
    ],
    look: [3, 4],
    lids: [3, 4],
    reach: [1.6, 0.9],
  },
  ferret: {
    shapes: [
      ["c", "circle", { ...c(8, 5.3, 4), fill: "var(--mascot-fur-light)" }],
      ["c", "circle", { ...c(32, 5.3, 4), fill: "var(--mascot-fur-light)" }],
      ["c", "rect", { ...r(4, 5.3, 32, 14.7, 7.35), fill: "var(--mascot-fur)" }],
      ["f", "rect", r(12.7, 8, 4, 9.3, 2)],
      ["f", "rect", r(23.3, 8, 4, 9.3, 2)],
    ],
    look: [3, 4],
    lids: [3, 4],
    parts: { 0: "ear-l", 1: "ear-r" },
    reach: [1.6, 1.1],
  },
  pixel: {
    shapes: [["f", "rect", crisp(9, 4, 8, 16)], ["f", "rect", crisp(23, 4, 8, 16)], ["g", "rect", crisp(9, 4, 4, 4)], ["g", "rect", crisp(23, 4, 4, 4)]],
    look: [0, 1, 2, 3],
    lids: [0, 1, 2, 3],
    pixel: true,
  },
  neon: { shapes: [["s", "rect", r(10.7, 3.3, 6.7, 17.3, 3.35)], ["s", "rect", r(22.7, 3.3, 6.7, 17.3, 3.35)]], look: [0, 1], lids: [0, 1] },
  cursor: {
    face: [2],
    shapes: [["f", "rect", r(9.3, 2.7, 6.7, 13.3, 0)], ["f", "rect", r(24, 2.7, 6.7, 13.3, 0)], ["f", "rect", r(16.7, 19.2, 6.7, 2.1, 0)]],
    look: [0, 1],
    lids: [0, 1],
  },
  // An F lying down: its stem is the brow, its two arms are the eyes.
  monogram: {
    face: [0],
    shapes: [["c", "rect", { ...r(4, 2, 32, 6, 3), fill: PAPER }], ["f", "rect", r(17, 10.7, 6, 8, 3)], ["f", "rect", r(28, 10.7, 6, 12, 3)]],
    look: [1, 2],
    lids: [1, 2],
    reach: [1.4, 1],
  },
  // Its light is the island's color.
  firefly: {
    shapes: [
      ["c", "rect", { ...r(6.7, 2.7, 6.7, 18.7, 3.35), fill: PAPER }],
      ["c", "rect", { ...r(17.3, 2.7, 6.7, 18.7, 3.35), fill: PAPER }],
      ["f", "circle", { ...c(33.3, 12, 6.7), opacity: 0.3 }],
      ["f", "circle", c(33.3, 12, 3.7)],
    ],
    look: [0, 1],
    lids: [0, 1],
    reach: [1.6, 1.2],
  },
  eyes: { shapes: [["f", "rect", r(13, 6, 5, 12, 2.5)], ["f", "rect", r(22, 6, 5, 12, 2.5)]], look: [0, 1], lids: [0, 1] },
  lens: {
    shapes: [["s", "circle", c(20, 12, 8.5)], ["f", "circle", c(20, 12, 3.6)], ["h", "circle", c(22.4, 9.6, 1.1)]],
    look: [1, 2],
    lids: [1, 2],
  },
  owl: {
    face: [1, 2, 5],
    shapes: [
      ["s", "path", { d: "M7 2l6 4M33 2l-6 4" }],
      ["s", "circle", c(13, 12, 6)],
      ["s", "circle", c(27, 12, 6)],
      ["f", "circle", c(13, 12, 2.3)],
      ["f", "circle", c(27, 12, 2.3)],
      ["f", "path", { d: "M18.3 17h3.4L20 21z" }],
    ],
    look: [3, 4],
    lids: [1, 2, 3, 4],
    // A flattened ring reads as eyes turned sideways: the lids draw a curve instead.
    closed: [["s", "path", { d: "M7.5 12.5q5.5 4.2 11 0M21.5 12.5q5.5 4.2 11 0" }]],
    happy: [["s", "path", { d: "M8 14q5-5.5 10 0M22 14q5-5.5 10 0" }]],
  },
  cat: {
    shapes: [
      ["f", "path", { d: "M8 22V2l7 7h10l7-7v20z" }],
      ["h", "ellipse", { cx: 15.5, cy: 15, rx: 2, ry: 3 }],
      ["h", "ellipse", { cx: 24.5, cy: 15, rx: 2, ry: 3 }],
    ],
    look: [1, 2],
    lids: [1, 2],
  },
  ghost: {
    shapes: [
      ["f", "path", { d: "M10 22V11a10 10 0 0 1 20 0v11l-3.3-2.6-3.4 2.6-3.3-2.6-3.3 2.6-3.4-2.6z" }],
      ["h", "circle", c(16.5, 11, 2)],
      ["h", "circle", c(23.5, 11, 2)],
    ],
    look: [1, 2],
    lids: [1, 2],
  },
  robot: {
    shapes: [
      ["s", "path", { d: "M20 2.5v4" }],
      ["f", "circle", c(20, 2.4, 1.8)],
      ["s", "rect", r(9, 7, 22, 15, 4)],
      ["f", "rect", r(14, 12, 4, 5, 1.2)],
      ["f", "rect", r(22, 12, 4, 5, 1.2)],
    ],
    look: [3, 4],
    lids: [3, 4],
  },
  mustache: {
    face: [0, 1, 2],
    shapes: [
      ["s", "circle", c(13, 10, 5)],
      ["s", "circle", c(27, 10, 5)],
      ["s", "path", { d: "M18 10h4" }],
      ["f", "circle", c(13, 10, 1.8)],
      ["f", "circle", c(27, 10, 1.8)],
      ["s", "path", { d: "M9 3.4q4-2.2 8 0" }],
      ["s", "path", { d: "M23 3.4q4-2.2 8 0" }],
      ["f", "path", { d: "M20 19.5c-2-3-6-3-9 1 3 3 7 3 9 0 2 3 6 3 9 0-3-4-7-4-9-1z" }],
    ],
    look: [3, 4],
    lids: [3, 4],
    parts: { 5: "brow", 6: "brow", 7: "stache" },
    reach: [1.9, 1.4],
    // Lower, they would land on the glasses.
    browDown: 0,
  },
  penguin: {
    shapes: [
      [
        "f",
        "path",
        {
          // The eye row is whole: the eyes are the two holes below, free to move.
          d: "M16 1h8v2h-8zM14 3h12v2h-12zM12 5h16v2h-16zM12 7h16v2h-16zM12 9h6v2h-6zM22 9h6v2h-6zM10 11h6v6h-6zM24 11h6v6h-6zM12 17h4v2h-4zM24 17h4v2h-4zM12 19h16v2h-16zM14 21h4v2h-4zM22 21h4v2h-4z",
          "shape-rendering": "crispEdges",
        },
      ],
      ["h", "rect", { x: 16, y: 5, width: 2, height: 2, "shape-rendering": "crispEdges" }],
      ["h", "rect", { x: 22, y: 5, width: 2, height: 2, "shape-rendering": "crispEdges" }],
    ],
    look: [1, 2],
    lids: [1, 2],
    pixel: true,
  },
  skull: {
    face: [1, 2, 5, 6],
    shapes: [
      ["f", "path", { d: "M20 1.5C13.6 1.5 9.5 5.8 9.5 11.1c0 3.1 1.4 5.4 3.6 6.8V21a1.5 1.5 0 0 0 1.5 1.5h10.8a1.5 1.5 0 0 0 1.5-1.5v-3.1c2.2-1.4 3.6-3.7 3.6-6.8 0-5.3-4.1-9.6-10.5-9.6z" }],
      ["h", "ellipse", { cx: 15.6, cy: 11.3, rx: 2.9, ry: 3.1 }],
      ["h", "ellipse", { cx: 24.4, cy: 11.3, rx: 2.9, ry: 3.1 }],
      ["f", "circle", c(15.6, 11.5, 1.15)],
      ["f", "circle", c(24.4, 11.5, 1.15)],
      ["h", "path", { d: "M20 14.2l-1.4 2.6h2.8z" }],
      ["k", "path", { d: "M17.2 19.3v3.2M20 19.3v3.2M22.8 19.3v3.2" }],
    ],
    look: [3, 4],
    lids: [3, 4],
    reach: [1.3, 1.3],
  },
  ninja: {
    face: [1],
    shapes: [
      ["f", "circle", c(20, 12, 10.3)],
      ["h", "rect", r(8.8, 8.4, 22.4, 6.6, 3.2)],
      ["f", "ellipse", { cx: 16, cy: 12.3, rx: 2.1, ry: 1.35 }],
      ["f", "ellipse", { cx: 24, cy: 12.3, rx: 2.1, ry: 1.35 }],
      ["t", "path", { d: "M13 9.9l4.2.9" }],
      ["t", "path", { d: "M27 9.9l-4.2.9" }],
      ["s", "path", { d: "M29.4 6.4l5.6-3.4M29.8 8l5.8-.8" }],
    ],
    look: [2, 3],
    lids: [2, 3],
    parts: { 4: "brow", 5: "brow" },
    reach: [1.4, 0.8],
  },
  bunny: {
    face: [7],
    shapes: [
      // Ellipses tilted inside the path, so a rotation of the ear never fights a transform attribute.
      ["f", "path", { d: "M14.32 1.26A2.3 5.3 -14 0 1 16.88 11.54A2.3 5.3 -14 0 1 14.32 1.26z" }],
      ["h", "path", { d: "M14.8 3A.8 3.3 -14 0 1 16.4 9.4A.8 3.3 -14 0 1 14.8 3z" }],
      ["f", "path", { d: "M25.68 1.26A2.3 5.3 14 0 1 23.12 11.54A2.3 5.3 14 0 1 25.68 1.26z" }],
      ["h", "path", { d: "M25.2 3A.8 3.3 14 0 1 23.6 9.4A.8 3.3 14 0 1 25.2 3z" }],
      ["f", "ellipse", { cx: 20, cy: 15.6, rx: 9.6, ry: 7.4 }],
      ["h", "circle", c(16.6, 15.2, 1.05)],
      ["h", "circle", c(23.4, 15.2, 1.05)],
      ["k", "path", { d: "M18.6 17.6q.7.9 1.4 0q.7.9 1.4 0" }],
    ],
    look: [5, 6],
    lids: [5, 6],
    parts: { 0: "ear-l", 1: "ear-l", 2: "ear-r", 3: "ear-r" },
    reach: [1.2, 0.8],
  },
  samurai: {
    face: [9],
    shapes: [
      ["f", "ellipse", { cx: 20, cy: 14.8, rx: 9.6, ry: 8 }],
      ["f", "circle", c(20, 4.9, 2.4)],
      ["k", "path", { d: "M17.9 7h4.2" }],
      ["h", "rect", r(10.4, 9.6, 19.2, 2.4, 1.2)],
      ["s", "path", { d: "M28.4 10.3l5.2-2.6M28.7 11.5l5.4 1" }],
      ["k", "path", { d: "M14.6 13.4l2.9.8" }],
      ["k", "path", { d: "M25.4 13.4l-2.9.8" }],
      ["h", "circle", c(17, 15.8, 1.1)],
      ["h", "circle", c(23, 15.8, 1.1)],
      ["k", "path", { d: "M19 18.8h2" }],
    ],
    look: [7, 8],
    lids: [7, 8],
    parts: { 1: "knot", 2: "knot", 5: "brow", 6: "brow" },
    reach: [1.2, 0.8],
  },
};

/** Where a shape goes in the mascot with volume (#254). */
export interface Placed {
  /** In the face, which moves the most; otherwise in the body. */
  face: boolean;
  /** A copy behind, darker, for the thickness: none for the face. */
  depth: "fill" | "line" | null;
}

/** Every shape of a drawing, placed: the face takes the eyes, the eyebrows, the mustache and `face`. */
export function placeShapes(design: Design): Placed[] {
  const face = new Set([...(design.look ?? []), ...(design.face ?? [])]);
  for (const [i, part] of Object.entries(design.parts ?? {})) if (part === "brow" || part === "stache") face.add(Number(i));
  return design.shapes.map(([kind, , attrs], i) => {
    if (face.has(i) || !"fcst".includes(kind)) return { face: face.has(i), depth: null };
    const line = kind === "s" || kind === "t" || attrs.fill === "none";
    return { face: false, depth: line ? "line" : "fill" };
  });
}
