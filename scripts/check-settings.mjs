// What the search of the island's Settings finds (#311). Run by `npm run
// check`; Node strips the types of the file it imports.
import assert from "node:assert/strict";

import { find } from "../src/settings/find.ts";

const line = (title, about = "", around = "") => ({ title, about, around });
const lines = [
  line("Avisos e sons", "Cada cor quer dizer uma coisa só", "Personalização som sons cores"),
  line("Horário de silêncio", "Das 19h às 9h não toca", "Avisos e sons"),
  line("Volume", "De todos os sons", "Avisos e sons"),
  line("Cor principal", "", "Aparência Cores"),
  line("Contas", "", "GitHub github contas"),
  line("Entrar no GitHub", "", "GitHub"),
];
const names = (query, most = 12) => find(lines, query, most).map((one) => one.title);

assert.deepEqual(names("silencio"), ["Horário de silêncio"], "no accent needed");
assert.deepEqual(names("SOM"), ["Avisos e sons", "Volume"], "som finds sons, the one named so first");
assert.deepEqual(names("contas"), ["Contas"]);
assert.deepEqual(names("conta github"), ["Contas"], "the page's words count with the line's own");
assert.deepEqual(names("github"), ["Entrar no GitHub"], "but alone they are not enough");
assert.deepEqual(names("cores"), [], "not where only the page has it: \"Cor principal\" is found by \"cor\"");
assert.deepEqual(names("cor"), ["Cor principal", "Avisos e sons"]);
assert.deepEqual(names("xyz"), []);
assert.deepEqual(names("  "), []);
assert.equal(names("a", 2).length, 2, "no more than asked for");
console.log("settings: ok");
