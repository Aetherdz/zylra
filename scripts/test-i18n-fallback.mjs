// Imp 10: guards the active -> en -> key fallback in makeT().
import assert from "node:assert/strict";
import { en, makeT } from "../src/i18n.ts";
import { dictionaries } from "../src/i18n.ts";

const arabic = makeT("ar");
assert.equal(arabic("save"), "حفظ", "active Arabic string wins");
// Force a missing key through the untyped runtime edge.
const missing = "definitelyMissingKeyForTest";
assert.equal(arabic(missing), missing, "unknown key falls back to itself");
// A key missing from the active dictionary falls back to English.
const ar = dictionaries.ar;
const saved = ar.appName;
delete ar.appName;
try {
  assert.equal(makeT("ar")("appName"), en.appName, "missing Arabic key falls back to en");
} finally {
  ar.appName = saved;
}
assert.equal(arabic("extensionInstalledFor", { targets: "Chrome" }).includes("Chrome"), true);
console.log("i18n fallback test passed");
