// Tokenizes a Rust file with VS Code's Rust grammar plus the fstrs injection, the way VS Code
// does, and prints each token with its innermost scope.
//
// Usage: node tokenize.mjs <node_modules dir with vscode-textmate + vscode-oniguruma>
//                          <rust.tmLanguage.json> <fstrs.injection.json> <file.rs> [line filter]

import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import path from "node:path";

const [modules, rustGrammar, injection, file, filter] = process.argv.slice(2);
const require = createRequire(path.join(path.resolve(modules), "x.js"));
const textmate = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const wasm = readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm")).buffer;
await oniguruma.loadWASM(wasm);

const registry = new textmate.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
    createOnigString: (s) => new oniguruma.OnigString(s),
  }),
  loadGrammar: async (scope) => {
    const grammarPath = { "source.rust": rustGrammar, "fstrs.injection": injection }[scope];
    return grammarPath ? textmate.parseRawGrammar(readFileSync(grammarPath, "utf8"), grammarPath) : null;
  },
  getInjections: (scope) => (scope === "source.rust" ? ["fstrs.injection"] : []),
});

const grammar = await registry.loadGrammar("source.rust");
let state = textmate.INITIAL;
readFileSync(file, "utf8").split(/\r?\n/).forEach((line, index) => {
  const result = grammar.tokenizeLine(line, state);
  state = result.ruleStack;
  if (filter && !line.includes(filter)) return;
  console.log(`--- ${index + 1}: ${line}`);
  for (const token of result.tokens) {
    const text = line.slice(token.startIndex, token.endIndex);
    if (!text.trim()) continue;
    console.log(`  ${JSON.stringify(text).padEnd(22)} ${token.scopes.slice(1).join(" > ")}`);
  }
});
