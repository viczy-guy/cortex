/**
 * The mascot gallery. Each mascot is a few shapes on a 40×24 grid, drawn in
 * `currentColor` so the island's state color reaches it. Holes (pupils, eyes
 * on a filled body) use `--mascot-hole`, the color of what is behind. The
 * ones with a body of their own (#193) keep its colors, and the island's
 * color goes to the eyes, or to the light. The drawings are in
 * `mascot-designs.ts`.
 */

import { t } from "./i18n";
import { DESIGNS, type Mascot, MASCOTS, type Part, type Shape } from "./mascot-designs";

export { DESIGNS, type Mascot, MASCOTS, type Shape };

/** The mascot's name, in the current language (#154). */
export const mascotName = (mascot: Mascot): string => t(`mascot.${mascot}`);

const SVG = "http://www.w3.org/2000/svg";
const KIND = { f: "m-fill", s: "m-stroke", t: "m-stroke-thin", h: "m-hole", k: "m-hole-line", c: "m-own", g: "m-glint" } as const;

export function shapeNode([kind, tag, attrs]: Shape, extra?: string): SVGElement {
  const shape = document.createElementNS(SVG, tag);
  shape.setAttribute("class", extra ? `${KIND[kind]} ${extra}` : KIND[kind]);
  for (const [name, value] of Object.entries(attrs)) shape.setAttribute(name, String(value));
  return shape;
}

function group(className: string): SVGGElement {
  const g = document.createElementNS(SVG, "g");
  g.setAttribute("class", className);
  return g;
}

/**
 * The mascot as an SVG element, or `null` for "none". Its pieces are named for
 * the lively mascot (#145): `m-body` jumps, `m-head` turns, `m-look` holds the
 * eyes that follow the mouse, `m-follow` holds the eyebrows that go with them,
 * `m-lid` closes, `m-closed` and `m-happy` replace
 * the lids where flattening them would not read.
 */
export function mascotSvg(mascot: Mascot, className = "mascot"): SVGSVGElement | null {
  if (mascot === "none") return null;
  const design = DESIGNS[mascot];
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 40 24");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  const body = group("m-body");
  const head = group("m-head");
  body.append(head);
  if (design.tilt) {
    // Outside `m-body`, whose moves are CSS transforms: they would replace this one.
    const lean = group("m-tilt");
    lean.setAttribute("transform", `rotate(${design.tilt} 20 12)`);
    lean.append(body);
    svg.append(lean);
  } else svg.append(body);
  let look: SVGGElement | null = null;
  let follow: SVGGElement | null = null;
  let part: { name: Part; g: SVGGElement } | null = null;
  design.shapes.forEach((shape, i) => {
    const node = shapeNode(shape, design.lids?.includes(i) ? "m-lid" : undefined);
    const name = design.parts?.[i];
    if (design.look?.includes(i)) {
      if (!look) {
        look = group("m-look");
        head.append(look);
      }
      look.append(node);
    } else if (name) {
      if (part?.name !== name) {
        part = { name, g: group(`m-${name}`) };
        // Eyebrows go where the eyes look, all in one group: `m-brow` keeps its rise and sink.
        if (name === "brow") {
          if (!follow) {
            follow = group("m-follow");
            head.append(follow);
          }
          follow.append(part.g);
        } else head.append(part.g);
      }
      part.g.append(node);
    } else head.append(node);
    if (name !== part?.name) part = null;
  });
  for (const alt of ["closed", "happy"] as const) {
    const shapes = design[alt];
    if (!shapes) continue;
    const g = group(`m-alt m-${alt}`);
    for (const shape of shapes) g.append(shapeNode(shape));
    head.append(g);
  }
  return svg;
}

/** How a mascot's eyes move (#145): how far, in grid units, by whole pixels or not, and how far down the eyebrows go with them. */
export function mascotReach(mascot: Mascot): { reach: [number, number]; pixel: boolean; browDown: number } {
  if (mascot === "none") return { reach: [0, 0], pixel: false, browDown: 0 };
  const design = DESIGNS[mascot];
  const look = Boolean(design.look?.length);
  return { reach: design.reach ?? (look ? [2.2, 1.6] : [1.1, 0.8]), pixel: Boolean(design.pixel), browDown: design.browDown ?? 1 };
}
