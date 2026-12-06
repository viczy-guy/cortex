/**
 * The road (#265): while Ferlo updates, a small car drives at night with the
 * new version's parcel on its roof, the user's mascot at the wheel; the
 * city, the hills, the lamps and the lane go by, each at its own pace.
 * Installed, it speeds off to the right and Ferlo restarts; on an error it
 * stops where it was, hazard lights on, a triangle on the lane, the mascot's
 * eyes wide. Always night, in both themes: it is a drawing. After the update,
 * the new version comes back on the same road at dawn (`dawn`): the world
 * stands still and the opening (opening.ts) brings the car in. Its times are
 * in road.css; with Reduce motion it all stands still.
 */

import { el, shape } from "../shared/dom";
import { momentMascot, setBase } from "../shared/mascot-moments";
import type { Mascot } from "../shared/mascots";

/** The scene's width: the city, the hills and the lamps repeat at it, drawn twice to scroll. */
const W = 460;

/** The same noise every time: the same city. */
function hash(a: number, b: number): number {
  const v = Math.sin(a * 12.9898 + b * 78.233) * 43758.5453;
  return v - Math.floor(v);
}
const f = (n: number): string => n.toFixed(1);

function art(viewBox: string, className: string | null, ...children: SVGElement[]): SVGElement {
  return shape("svg", { viewBox, ...(className ? { class: className } : {}), "aria-hidden": "true" }, ...children);
}

/** A strip that scrolls, its drawing twice as wide as the scene. */
function strip(className: string, height: number, ...children: SVGElement[]): HTMLElement {
  const node = el("div", `strip ${className}`);
  node.append(art(`0 0 ${2 * W} ${height}`, null, ...children));
  return node;
}

function stars(): SVGElement {
  const dots = Array.from({ length: 34 }, (_, i) => shape("circle", { cx: f(hash(i, 1) * W), cy: f(hash(i, 2) * 140), r: f(0.5 + hash(i, 3) * 0.9) }));
  return art(`0 0 ${W} 150`, "rstars", ...dots);
}

function city(): HTMLElement {
  const blocks: [x: number, w: number, h: number][] = [];
  for (let x = 0, i = 0; x < W; i++) {
    const w = Math.min(24 + Math.floor(hash(i, 4) * 26), W - x);
    blocks.push([x, w, 40 + Math.floor(hash(i, 5) * 80)]);
    x += w + Math.floor(hash(i, 6) * 4);
  }
  let walls = "";
  let lit = "";
  for (const ox of [0, W]) {
    for (const [x, w, h] of blocks) {
      walls += `M${ox + x} 134V${134 - h}h${w}V134z`;
      for (let wy = 134 - h + 6; wy < 126; wy += 9) {
        for (let wx = x + 4; wx < x + w - 5; wx += 7) if (hash(wx, wy) < 0.3) lit += `M${ox + wx} ${wy}h3v4h-3z`;
      }
    }
  }
  return strip("city", 134, shape("path", { class: "bld", d: walls }), shape("path", { class: "wl", d: lit }));
}

function hills(): HTMLElement {
  const y = (x: number): number => 30 - 12 * Math.sin((2 * Math.PI * x) / W) - 7 * Math.sin((4 * Math.PI * x) / W + 1);
  let line = "M0 62";
  for (let x = 0; x <= 2 * W; x += 10) line += `L${x} ${f(y(x))}`;
  const trees: SVGElement[] = [];
  for (const ox of [0, W]) {
    for (const x of [36, 92, 150, 238, 300, 352, 418]) {
      trees.push(
        shape("rect", { class: "tree", x: ox + x - 1, y: f(y(x) - 4), width: 2, height: 6 }),
        shape("circle", { class: "tree", cx: ox + x, cy: f(y(x) - 9), r: 5 + (x % 4) }),
      );
    }
  }
  return strip("hills", 62, shape("path", { class: "hill", d: `${line}L${2 * W} 62z` }), ...trees);
}

function lamps(): HTMLElement {
  const defs = shape(
    "defs",
    {},
    shape("radialGradient", { id: "road-lamp" }, shape("stop", { offset: 0, class: "glow-in" }), shape("stop", { offset: 1, class: "glow-out" })),
    shape("linearGradient", { id: "road-cone", x1: 0, y1: 0, x2: 0, y2: 1 }, shape("stop", { offset: 0, class: "cone-in" }), shape("stop", { offset: 1, class: "glow-out" })),
  );
  const posts = [70, 300, 530, 760].flatMap((x) => [
    shape("path", { class: "cone", fill: "url(#road-cone)", d: `M${x + 13} 9L${x + 21} 9L${x + 48} 98L${x - 14} 98z` }),
    shape("ellipse", { class: "lglow", fill: "url(#road-lamp)", cx: x + 17, cy: 9, rx: 18, ry: 11 }),
    shape("rect", { class: "post", x: x - 1.5, y: 6, width: 3, height: 92 }),
    shape("path", { class: "arm", d: `M${x} 8q0-5 7-5h6` }),
    shape("rect", { class: "head", x: x + 11, y: 4, width: 12, height: 4, rx: 2 }),
  ]);
  return strip("lamps", 98, defs, ...posts);
}

/** The car from its side, facing right, on a 176 × 112 grid (its roof at y = 14). */
const BODY = "M16 82L26 82A18 18 0 0 1 62 82L116 82A18 18 0 0 1 152 82L162 82Q170 82 170 74L170 60Q170 50 160 49L148 48Q140 47 136 42L123 20Q119 14 112 14L62 14Q55 14 51 20L38 44Q35 48 28 48L16 49Q8 50 8 60L8 74Q8 82 16 82Z";
const WINDOW = "M62 20H110Q114 20 116 23L128 44H46L56 23Q58 20 62 20Z";
const CAR = "0 -12 176 112";

function wheel(cx: number): SVGElement {
  return shape(
    "g",
    { class: "wheel" },
    shape("circle", { class: "tire", cx, cy: 80, r: 14 }),
    shape("circle", { class: "rim", cx, cy: 80, r: 7.5 }),
    shape("path", { class: "spoke", d: `M${cx} 73.5V86.5M${cx - 5.6} 76.75L${cx + 5.6} 83.25M${cx - 5.6} 83.25L${cx + 5.6} 76.75` }),
    shape("circle", { class: "hub", cx, cy: 80, r: 2.4 }),
  );
}

function body(): SVGElement {
  const paint = shape("defs", {}, shape("linearGradient", { id: "road-paint", x1: 0, y1: 0, x2: 0, y2: 1 }, shape("stop", { offset: 0, class: "paint-top" }), shape("stop", { offset: 1, class: "paint-low" })));
  const lid = shape(
    "g",
    { class: "lid" },
    shape("rect", { class: "pbox", x: 68, y: -3, width: 38, height: 5, rx: 1.5 }),
    shape("rect", { class: "rib", x: 85, y: -3, width: 4, height: 5 }),
    shape("path", { class: "bow", d: "M87 -3c-3-5-9-4-7 0zM87 -3c3-5 9-4 7 0z" }),
  );
  const parcel = shape(
    "g",
    { class: "parcel" },
    shape("rect", { class: "pbox", x: 70, y: 1, width: 34, height: 13, rx: 2 }),
    shape("rect", { class: "rib", x: 85, y: 1, width: 4, height: 13 }),
    lid,
  );
  return art(
    CAR,
    null,
    paint,
    shape("path", { class: "body", "fill-rule": "evenodd", d: `${BODY}${WINDOW}` }),
    shape("path", { class: "glare", d: "M70 21h12L66 43H55z" }),
    shape("path", { class: "trim", d: "M86 48V78M94 56h8" }),
    shape("rect", { class: "bumper", x: 158, y: 72, width: 15, height: 6, rx: 3 }),
    shape("rect", { class: "bumper", x: 3, y: 72, width: 15, height: 6, rx: 3 }),
    shape("ellipse", { class: "hl", cx: 166.5, cy: 57, rx: 3, ry: 4 }),
    shape("rect", { class: "tl", x: 8.5, y: 53, width: 4, height: 10, rx: 1.5 }),
    parcel,
  );
}

const warning = (): SVGElement =>
  art(
    "0 0 30 27",
    "warn",
    shape("path", { class: "warn-sign", d: "M15 2L28 25H2Z" }),
    shape("path", { class: "warn-mark", d: "M15 9.5v7" }),
    shape("circle", { class: "warn-dot", cx: 15, cy: 20.6, r: 1.5 }),
  );

export interface Road {
  root: HTMLElement;
  /** The user's mascot at the wheel. */
  driver: HTMLElement;
  /** Its words while it drives: what it does, the versions, how long. */
  hud: HTMLElement;
  /** Stopped where it was (an error); `lost`: the parcel fell off, the roof is empty. */
  stop(lost: boolean): void;
  /** Driving again ("Try again"). */
  drive(): void;
  /** Installed: it speeds off to the right. */
  leave(): void;
}

export function road(mascot: Mascot | null, dawn = false): Road {
  const root = el("div", dawn ? "road dawn" : "road");
  const car = el("div", "car");
  car.append(el("div", "beam"), el("i", "whoosh"), el("i", "whoosh"), el("i", "whoosh"));
  // The user's mascot, any of them; "No mascot" drives as the Sticker, as the opening's.
  const driver = momentMascot("road", mascot && mascot !== "none" ? mascot : "sticker", [0.5, 0]);
  const seat = el("div", "drv");
  seat.append(driver);
  const chassis = el("div", "chassis");
  chassis.append(art(CAR, null, shape("ellipse", { class: "cshadow", cx: 88, cy: 95, rx: 78, ry: 5 }), shape("path", { class: "glass", d: WINDOW })), seat, body());
  car.append(chassis, art(CAR, null, wheel(44), wheel(134)));
  const hud = el("div", "hud");
  root.append(el("div", "rsky"), stars(), el("div", dawn ? "sun" : "moon"), city(), hills(), lamps(), el("div", "asphalt"), el("div", "dash"), car, warning(), hud);
  for (const node of root.children) if (node !== hud) node.setAttribute("aria-hidden", "true");

  return {
    root,
    driver,
    hud,
    stop(lost) {
      root.classList.add("stop");
      root.classList.toggle("lost", lost);
      setBase(driver, "wide");
    },
    drive() {
      root.classList.remove("stop", "lost");
      setBase(driver, null);
    },
    leave() {
      root.classList.add("leave");
    },
  };
}
