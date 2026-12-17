// The commands each window calls (#259): Tauri refuses one missing from
// `generate_handler!`, from `build.rs` or from the window's capability, and
// the browser mocks used to try pages accept anything. Run by `npm run check`.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const read = (path) => readFileSync(path, "utf8");
// A command commented out is not there.
const code = (path) => read(path).replace(/\/\/.*$/gm, "");
const sources = (dir) => readdirSync(dir, { recursive: true }).filter((file) => file.endsWith(".ts")).map((file) => join(dir, file));

// `api` in src/shared/ipc.ts: each function and the command it invokes.
const api = read("src/shared/ipc.ts").split("export const api = {")[1].split("\n};")[0];
const commandOf = new Map(api.split(/\n {2}(?=\w+:)/).flatMap((part) => {
  const name = part.match(/^\s*(\w+):/)?.[1];
  const command = part.match(/invoke(?:<[^(]*>)?\("(\w+)"/)?.[1];
  return name && command ? [[name, command]] : [];
}));
const handled = code("src-tauri/src/lib.rs").split("generate_handler![")[1].split("])")[0];
const listed = code("src-tauri/build.rs");

for (const [window, capability] of [["island", "default"], ["settings", "settings"], ["splash", "splash"]]) {
  const allowed = JSON.parse(read(`src-tauri/capabilities/${capability}.json`)).permissions;
  // The island has Settings' pages inside (#311), not its window.
  const files = [...sources(`src/${window}`), ...(window === "island" ? sources("src/settings").filter((file) => !file.endsWith("settings/main.ts")) : [])];
  const called = new Set(files.flatMap((file) => [...read(file).matchAll(/\bapi\??\.(\w+)/g)].map((match) => match[1])));
  // Each window calls Rust: none found means this reading broke, not that it is fine.
  assert.ok(called.size > 0, `no api call found in src/${window}`);
  for (const name of called) {
    const command = commandOf.get(name);
    assert.ok(command, `src/${window} calls api.${name}, which invokes no command`);
    assert.match(handled, new RegExp(`\\b${command}\\b`), `${command}: not in lib.rs's generate_handler!`);
    assert.ok(listed.includes(`"${command}",`), `${command}: not in build.rs's COMMANDS`);
    assert.ok(allowed.includes(`allow-${command.replaceAll("_", "-")}`), `${command}: src/${window} may not call it (capabilities/${capability}.json)`);
  }
}
console.log("commands: ok");
