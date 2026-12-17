/**
 * Settings → Personalization → Appearance (#194): the mascot, the colors, how the closed
 * island shows an agent at work (#226), how the box appears (#86) and the
 * opening. Each choice with a picture of the closed island.
 */

import { el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { api, type BoxLayout, type IslandPrefs, type LookColor, type OpeningSwitch, WORKING_LOOKS, type WorkingLook } from "../../shared/ipc";
import { applyLook, PALETTES, restsInBrand } from "../../shared/look";
import { type Mascot, mascotName, MASCOTS } from "../../shared/mascots";
import { choices, errorLine, group, pageTitle, row, section, sectionFoot, setText, stackRow, switchRow, type SwitchRow } from "../../shared/ui/kit";
import { momentMascot, setMascot } from "../../shared/mascot-moments";
import { apply, S } from "../state";

/** The two in front (#194): the Sticker, the app's face, and the Bolt. */
const MAIN_MASCOTS: readonly Mascot[] = ["sticker", "bolt"];
const GALLERY: readonly Mascot[] = [...MAIN_MASCOTS, ...MASCOTS.filter((m) => !MAIN_MASCOTS.includes(m))];
const LOOK_COLORS: readonly LookColor[] = ["main", "body", "bandana"];
const OPENING_SWITCHES: readonly OpeningSwitch[] = ["animation", "sound"];
const BOX_LAYOUTS: readonly BoxLayout[] = ["row", "field", "fan"];

let draw: () => void = () => undefined;

/** An agent's icon, in its color. */
function agentDot(agent: "claude" | "codex" | "gemini" | "term", glyph: string): HTMLElement {
  return el("span", `agent-dot agent-${agent}`, glyph);
}

/** The closed island, with the user's mascot and what goes beside it. */
function pill(className = "", ...beside: Node[]): HTMLElement {
  const node = el("span", `pill ${className}`.trim());
  // The mascot reading looks down, toward the dots.
  node.append(momentMascot("pill", null, className === "reading" ? [0.5, 1] : null), ...beside);
  return node;
}

function workingPreview(look: WorkingLook): HTMLElement {
  if (look === "ring") {
    const ring = el("span", "ring");
    ring.append(agentDot("claude", "✳"));
    return pill("", ring);
  }
  if (look === "mascot") {
    const dots = el("span", "work-dots");
    dots.append(el("i"), el("i"));
    return pill("reading", dots);
  }
  return pill(look === "light" ? "light" : "");
}

function layoutPreview(layout: BoxLayout): HTMLElement {
  const field = (...inside: Node[]): HTMLElement => {
    const node = el("span", "box-field");
    node.append(...inside);
    return node;
  };
  if (layout === "row") {
    const box = el("span", "box-prev");
    const icons = el("span", "box-row");
    icons.append(agentDot("claude", "✳"), agentDot("codex", "◎"), agentDot("gemini", "✦"), agentDot("term", "›"));
    box.append(icons, field());
    return box;
  }
  if (layout === "field") {
    const box = el("span", "box-prev");
    box.append(field(agentDot("claude", "✳")));
    return box;
  }
  const fan = el("span", "fan");
  fan.append(el("span", "pill"), agentDot("claude", "✳"), agentDot("codex", "◎"), agentDot("gemini", "✦"));
  return fan;
}

/**
 * A row of ready-made colors, the app's own first, and the system's picker
 * for any other. Built once and updated in place: a redraw that replaced the
 * `<input type="color">` would take its open picker away.
 */
interface ColorControl {
  row: HTMLElement;
  swatches: [color: string | null, dot: HTMLButtonElement][];
  picker: HTMLInputElement;
}

function colorControl(which: LookColor, error: HTMLElement): ColorControl {
  const palette = el("span", "swatches");
  palette.setAttribute("role", "group");
  palette.setAttribute("aria-label", t(`look.${which}`));
  // `null` first: the app's own color, which is no pick. Last: a pick from outside the row.
  const swatches = [null, ...PALETTES[which], ""].map((color): [string | null, HTMLButtonElement] => {
    const dot = el("button", "swatch");
    dot.type = "button";
    dot.addEventListener("click", () => {
      // Read now: a redraw before its turn in the queue may paint this dot another color.
      const picked = color === null ? null : dot.dataset.color ?? null;
      void apply(() => api.lookSetColor(which, picked), error, draw);
    });
    palette.append(dot);
    return [color, dot];
  });
  const other = el("label", "swatch swatch-other", "+");
  other.title = t("look.other");
  const picker = el("input");
  picker.type = "color";
  picker.setAttribute("aria-label", t("look.other"));
  // A picker tells of every move (`input`), or only of the pick (`change`):
  // saved once it rests, and never through a redraw of this row.
  let pickTimer: number | undefined;
  const pick = (): void => {
    // Read now: once the picker closes, a redraw may put the saved color back in it.
    const color = picker.value;
    window.clearTimeout(pickTimer);
    pickTimer = window.setTimeout(() => void apply(() => api.lookSetColor(which, color), error, draw), 250);
  };
  picker.addEventListener("input", pick);
  picker.addEventListener("change", pick);
  other.append(picker);
  palette.append(other);
  const line = row(t(`look.${which}`), which === "main" ? t("look.mainNote") : "", palette);
  return { row: line.root, swatches, picker };
}

function showColor(control: ColorControl, prefs: IslandPrefs, which: LookColor): void {
  const shown = prefs[`color_${which}`];
  const own = prefs.own_colors[which];
  const listed = shown === own || PALETTES[which].includes(shown);
  for (const [preset, dot] of control.swatches) {
    const color = preset === null ? own : preset === "" ? shown : preset;
    dot.hidden = preset === "" && listed;
    dot.dataset.color = color;
    dot.style.background = color;
    dot.title = color;
    dot.setAttribute("aria-label", t("look.color", color));
    dot.setAttribute("aria-pressed", String(color === shown));
  }
  // While its picker is open, the input is the one that knows the color.
  if (document.activeElement !== control.picker) control.picker.value = shown;
}

export function lookPart(page: HTMLElement): void {
  const loadError = errorLine();
  const content = el("div", "page-body");

  // The mascot: the twenty-one, still and small, the Sticker and the Bolt first.
  const mascotError = errorLine();
  const gallery = choices(t("look.mascot"), GALLERY.map((value) => ({ value, label: mascotName(value), preview: momentMascot("gallery", value) })), (value) => void apply(() => api.islandSetMascot(value), mascotError, draw), "mascots");
  const galleryItems = [...gallery.el.children] as HTMLElement[];
  const mascotSection = section(t("look.mascot"));
  mascotSection.append(group(stackRow(gallery.el), mascotError), sectionFoot(t("island.note")));

  // The colors, and the closed island saying something, to see them together.
  const colorsError = errorLine();
  const controls = new Map(LOOK_COLORS.map((which) => [which, colorControl(which, colorsError)]));
  const samples = (["sticker", "bandana"] as const).map((mascot) => {
    const sample = el("span", "pill wide");
    sample.append(momentMascot("pill", mascot), el("span", "say", t("opening.work")));
    return sample;
  });
  const sampleRow = row(t("look.sample"), "", ...samples);
  const weak = el("p", "row-desc");
  const weakRow = stackRow(weak);
  const colorsSection = section(t("look.colors"));
  colorsSection.append(group(...[...controls.values()].map((c) => c.row), sampleRow.root, weakRow, colorsError), sectionFoot(t("look.colorsNote")));

  // Agents at work on the closed island, and how the box appears.
  const workingError = errorLine();
  const workingAbout = el("p", "choice-about");
  const working = choices(t("look.working"), WORKING_LOOKS.map((value) => ({ value, label: t(`look.working.${value}`), preview: workingPreview(value) })), (value) => {
    workingAbout.textContent = t(`look.workingAbout.${value}`);
    void apply(() => api.lookSetWorking(value), workingError, draw);
  }, "pills");
  const workingSection = section(t("look.working"));
  workingSection.append(group(stackRow(working.el, workingAbout), workingError));

  const callError = errorLine();
  const callAbout = el("p", "choice-about");
  const layouts = choices(t("look.call"), BOX_LAYOUTS.map((value) => ({ value, label: t(`look.layout.${value}`), preview: layoutPreview(value) })), (value) => {
    callAbout.textContent = t(`look.layoutNote.${value}`);
    void apply(() => api.lookSetBoxLayout(value), callError, draw);
  }, "pills");
  const callSection = section(t("look.call"));
  callSection.append(group(stackRow(layouts.el, callAbout), callError));

  // The opening: its animation and its sound.
  const openingError = errorLine();
  const openings = new Map<OpeningSwitch, SwitchRow>(OPENING_SWITCHES.map((which) => [
    which,
    switchRow(t(`look.opening.${which}`), t(`look.opening.${which}Note`), (on) => void apply(() => api.lookSetOpening(which, on), openingError, draw)),
  ]));
  const openingSection = section(t("look.opening"));
  openingSection.append(group(...[...openings.values()].map((r) => r.root), openingError), sectionFoot(t("look.openingNote")));

  content.append(mascotSection, colorsSection, workingSection, callSection, openingSection);
  page.append(pageTitle(t("nav.look"), t("page.look")), loadError, content);

  draw = () => {
    const prefs = S.island;
    setText(loadError, prefs ? "" : S.islandError ?? "");
    content.hidden = !prefs;
    if (!prefs) return;
    applyLook(prefs);
    setMascot(prefs.mascot);
    document.body.classList.toggle("mascot-plain", !restsInBrand(prefs, prefs.mascot));
    gallery.set(prefs.mascot);
    GALLERY.forEach((mascot, i) => galleryItems[i]?.classList.toggle("in-brand", restsInBrand(prefs, mascot)));
    for (const [which, control] of controls) showColor(control, prefs, which);
    // The bandana's color, only for who wears it; the sample is the mascot those colors dress.
    controls.get("bandana")!.row.hidden = prefs.mascot !== "bandana";
    samples[0]!.hidden = prefs.mascot === "bandana";
    samples[1]!.hidden = prefs.mascot !== "bandana";
    weakRow.hidden = prefs.body_fallback === null;
    weak.textContent = prefs.body_fallback === null ? "" : t(prefs.body_fallback === "white" ? "look.weakWhite" : "look.weakBlack");
    working.set(prefs.working);
    workingAbout.textContent = t(`look.workingAbout.${prefs.working}`);
    layouts.set(prefs.box_layout);
    callAbout.textContent = t(`look.layoutNote.${prefs.box_layout}`);
    for (const [which, line] of openings) line.control.set(which === "animation" ? prefs.opening : prefs[`opening_${which}`]);
  };
  draw();
}

export const drawLook = (): void => draw();
