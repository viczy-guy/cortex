/**
 * What you selected stays selected when the open island draws its nodes anew
 * (any agent event): found again by its place, and only over the same words.
 */

/** The way from `.main` down to `node`, child by child; `null` when it is elsewhere. */
function wayTo(root: HTMLElement, node: Node | null): number[] | null {
  const main = root.querySelector(".main");
  if (!node || !main?.contains(node)) return null;
  const way: number[] = [];
  for (let at = node; at !== main && at.parentNode; at = at.parentNode) way.unshift(Array.prototype.indexOf.call(at.parentNode.childNodes, at));
  return way;
}

const follow = (root: HTMLElement, way: number[]): Node | null | undefined =>
  way.reduce<Node | null | undefined>((at, nth) => at?.childNodes[nth], root.querySelector(".main"));

export function keepSelection(root: HTMLElement, draw: () => void): void {
  const now = window.getSelection();
  const text = now?.toString();
  if (!now || !text) {
    draw();
    return;
  }
  const { anchorOffset, focusOffset } = now;
  const from = wayTo(root, now.anchorNode);
  const to = wayTo(root, now.focusNode);
  draw();
  const start = from && follow(root, from);
  const end = to && follow(root, to);
  if (!start || !end) return;
  const size = (node: Node): number => (node instanceof Text ? node.length : node.childNodes.length);
  if (anchorOffset <= size(start) && focusOffset <= size(end)) now.setBaseAndExtent(start, anchorOffset, end, focusOffset);
  if (now.toString() !== text) now.removeAllRanges();
}
