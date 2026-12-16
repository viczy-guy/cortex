/**
 * What Claude says of a pull request that asks for your review (#305): the
 * risk and why, a summary, what to look at. Rust reads it once per commit
 * and asks; here it is only drawn, and every word of it as plain text. It
 * never says whether to approve: that is your click.
 */

import { button, el } from "../../shared/dom";
import { t } from "../../shared/i18n";
import { type Analysis, type AnalysisView, api } from "../../shared/ipc";
import { errorText } from "../atlantis/explain";
import { requestsView } from "../conversations/conversations";
import { keepFocus } from "../history/history";

let views = new Map<string, AnalysisView>();
/** The ones whose points are all shown, until the island starts again. */
const whole = new Set<string>();

export function setAnalyses(now: AnalysisView[]): void {
  views = new Map(now.map((view) => [view.url, view]));
}

const isOn = (): boolean => requestsView()?.reviewer.pulls === true;
const TONES: Record<Analysis["risk"], "green" | "amber" | "red"> = { low: "green", medium: "amber", high: "red" };

function read(url: string): Analysis | null {
  const view = isOn() ? views.get(url) : undefined;
  return view?.state === "done" ? view.analysis : null;
}

/** "low risk: only versions change", on Home, the pill and the peek; none while it is read. */
export function riskLine(url: string): string {
  const analysis = read(url);
  return analysis ? `${t(`ana.risk.${analysis.risk}`)}: ${analysis.why}` : "";
}

/** The risk on a row, or that it is being read. */
export function riskChip(url: string): HTMLElement | null {
  const analysis = read(url);
  if (analysis) return el("span", `pr-chip risk tone-${TONES[analysis.risk]}`, t(`ana.risk.${analysis.risk}`));
  return isOn() && views.get(url)?.state === "reading" ? el("span", "rev-where", t("ana.reading")) : null;
}

/** The analysis in the open row; nothing while it is off. */
export function analysisBox(url: string, redraw: () => void): HTMLElement[] {
  if (!isOn()) return [];
  const box = el("section", "ana");
  box.setAttribute("aria-label", t("ana.title"));
  const view = views.get(url);
  if (view?.state === "failed") {
    const foot = el("div", "ana-foot");
    foot.append(button("btn-text", t("ana.again"), () => void api.analysisAgain(url)));
    box.append(el("p", "ana-why", t("ana.failed", errorText(view.error))), foot);
    return [box];
  }
  if (view?.state !== "done") {
    box.append(el("p", "ana-why", t(view ? "ana.readingLong" : "ana.waiting")));
    return [box];
  }
  const { risk, why, summary, points, talks_to_ai, read: readFiles, files } = view.analysis;
  const head = el("div", "ana-head");
  head.append(el("span", undefined, t("ana.title")), el("span", `pr-chip risk tone-${TONES[risk]}`, t(`ana.risk.${risk}`)));
  box.append(head);
  if (talks_to_ai) box.append(el("p", "ana-ai", `⚠ ${t("ana.talksToAi")}`));
  box.append(el("p", undefined, summary), el("p", "ana-why", t("ana.why", why)));
  const open = whole.has(url);
  const [first] = points;
  if (first && !open) {
    const line = el("p", "ana-why", `${t("ana.look")} `);
    line.append(...pointWords(first));
    box.append(line);
  } else if (open) {
    const list = el("ul");
    for (const point of points) {
      const item = el("li");
      item.append(...pointWords(point));
      list.append(item);
    }
    box.append(list);
  }
  const foot = el("div", "ana-foot");
  foot.append(el("span", undefined, readFiles < files ? `${t("explain.note")} · ${t("ana.partly", readFiles, files)}` : t("explain.note")));
  if (points.length > 1) {
    const more = keepFocus(button("btn-text", open ? t("ana.less") : t("ana.points", points.length), () => {
      if (open) whole.delete(url);
      else whole.add(url);
      redraw();
    }), `ana ${url}`);
    more.setAttribute("aria-expanded", String(open));
    foot.append(more);
  }
  box.append(foot);
  return [box];
}

function pointWords(point: Analysis["points"][number]): (Node | string)[] {
  return point.file ? [`${point.text} `, el("code", undefined, point.line ? `${point.file}:${point.line}` : point.file)] : [point.text];
}

/** Offered once, over the first review asked, while you have not answered it: it uses your own Claude account. */
export function analysisOffer(): HTMLElement[] {
  const view = requestsView();
  if (!view || (view.reviewer.pulls ?? null) !== null || !view.agents.some((agent) => agent.id === "claude-code" && agent.path)) return [];
  const box = el("section", "ana ana-offer");
  const foot = el("div", "ana-foot");
  const turn = (on: boolean) => () => void api.analysisTurn(on);
  foot.append(button("btn-neutral", t("ana.notNow"), turn(false)), button("btn-allow", t("ana.turnOn"), turn(true)));
  box.append(el("p", undefined, t("ana.offer")), el("p", "ana-why", t("ana.offerNote")), foot);
  return [box];
}
