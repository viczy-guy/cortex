/**
 * The people's photos (#90): downloaded by the app, handed over as `data:`
 * URLs; without one (offline, no photo yet), the initial in a circle.
 */

import { el } from "../../shared/dom";

const photos = new Map<string, string>();
/** Each photo's version, from one counter, only while it is here. */
const versions = new Map<string, number>();
let version = 0;

/** The photos Rust has, by login in lower case. */
export function setPhotos(urls: Record<string, string>): void {
  const before = new Map(photos);
  photos.clear();
  for (const [login, url] of Object.entries(urls)) {
    if (url.startsWith("data:image/")) photos.set(login, url);
  }
  for (const [login, url] of photos) if (before.get(login) !== url) versions.set(login, ++version);
  for (const login of versions.keys()) if (!photos.has(login)) versions.delete(login);
}

/** Changes with `login`'s photo: a line drawn with it redraws when it comes or is renewed. */
export const photoKey = (login: string): number => versions.get(login.toLowerCase()) ?? 0;

/** Someone's photo, or their initial, named on hover. `name`: how they are called, a robot's login being "cursor[bot]". */
export function face(login: string, className: string, name = login): HTMLElement {
  const url = photos.get(login.toLowerCase());
  if (!url) return initial(name, className);
  const img = el("img", className);
  img.alt = "";
  img.title = name;
  // A photo that does not draw (a damaged file) gives way to the initial.
  img.addEventListener("error", () => img.replaceWith(initial(name, className)), { once: true });
  img.src = url;
  return img;
}

function initial(login: string, className: string): HTMLElement {
  const node = el("span", `${className} face-initial`, login.slice(0, 1).toUpperCase());
  node.title = login;
  // The name stands beside it: read once.
  node.setAttribute("aria-hidden", "true");
  return node;
}
