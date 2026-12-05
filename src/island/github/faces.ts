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

/** Someone's photo, or their initial, named on hover. */
export function face(login: string, className: string): HTMLElement {
  const url = photos.get(login.toLowerCase());
  if (url) {
    const img = el("img", className) as HTMLImageElement;
    img.src = url;
    img.alt = "";
    img.title = login;
    return img;
  }
  const initial = el("span", `${className} face-initial`, login.slice(0, 1).toUpperCase());
  initial.title = login;
  return initial;
}
