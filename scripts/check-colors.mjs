// No color literal outside src/theme/tokens.css (#244): a component names
// what the color means, so a theme swaps it in one place. Run by
// `npm run check`. Drawings in markup (the opening's SVG) are not checked.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const TOKENS = join("src", "theme", "tokens.css");
// shortcut: named colors (`red`) pass; add them if one ever slips in.
const LITERAL = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/gi;

const files = readdirSync("src", { recursive: true })
  .map((f) => join("src", f))
  .filter((f) => f.endsWith(".css") && f !== TOKENS);

let failed = 0;
for (const file of files) {
  // Comments blanked, line breaks kept, so the line numbers stay right.
  const css = readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " "));
  css.split("\n").forEach((line, i) => {
    for (const [hit] of line.matchAll(LITERAL)) {
      console.error(`${file}:${i + 1}: color literal ${hit}; name it in ${TOKENS}`);
      failed++;
    }
  });
}
if (failed) process.exit(1);
