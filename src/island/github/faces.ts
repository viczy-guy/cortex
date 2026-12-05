/**
 * The people's photos (#90): downloaded by the app, handed over as `data:`
 * URLs; without one (offline, no photo yet), the initial in a circle.
 */

import { el } from "../../shared/dom";

const photos = new Map<string, string>();

/** The photos Rust has, by login in lower case. */
export function setPhotos(urls: Record<string, string>): void {
  photos.clear();
  for (const [login, url] of Object.entries(urls)) {
    if (url.startsWith("data:image/")) photos.set(login, url);
  }
}

/** Whether `login`'s photo is here: a line drawn with the initial redraws once it is. */
export const hasPhoto = (login: string): boolean => photos.has(login.toLowerCase());

/** Someone's photo, or their initial, named on hover. */
export function face(login: string, className: string): HTMLElement {
  const url = photos.get(login.toLowerCase());
  if (!url) return initial(login, className);
  const img = el("img", className);
  img.alt = "";
  img.title = login;
  // A photo that does not draw (a damaged file) gives way to the initial.
  img.addEventListener("error", () => img.replaceWith(initial(login, className)), { once: true });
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
