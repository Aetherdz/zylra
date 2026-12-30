// Submits every prerendered page (six languages × landing + Windows help) to
// IndexNow (Bing, Yandex, Seznam, Naver). The key file lives in
// website/public/<key>.txt and is served from the site root, which is how
// IndexNow verifies ownership. Run after a deploy:
//   npm run indexnow
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

const HOST = "zylra.aether-dz.cv";
const publicDir = fileURLToPath(new URL("../website/public/", import.meta.url));
const keyFile = readdirSync(publicDir).find((name) => /^[a-f0-9]{32}\.txt$/.test(name));
if (!keyFile) {
  console.error("IndexNow: no 32-hex key file found in website/public/");
  process.exit(1);
}
const key = readFileSync(`${publicDir}${keyFile}`, "utf8").trim();
// Mirrors LANGUAGE_PATH and PAGE_SLUGS in website/src/i18n.ts.
const prefixes = ["", "/ar", "/ru", "/zh", "/fr", "/hi"];
const slugs = ["", "/features/", "/browser-extension/", "/download/", "/command-line/", "/faq/", "/windows-extension-help/"];
// English documentation pages under /docs/ (website/src/docs.generated.json).
const docs = JSON.parse(
  readFileSync(new URL("../website/src/docs.generated.json", import.meta.url), "utf8"),
).docs;
const urls = [
  ...prefixes.flatMap((prefix) => slugs.map((slug) => `${prefix}${slug || "/"}`)),
  "/docs/",
  ...docs.map((doc) => `/docs/${doc.slug}/`),
].map((path) => `https://${HOST}${path}`);

const response = await fetch("https://api.indexnow.org/indexnow", {
  method: "POST",
  headers: { "Content-Type": "application/json; charset=utf-8" },
  body: JSON.stringify({
    host: HOST,
    key,
    keyLocation: `https://${HOST}/${keyFile}`,
    urlList: urls,
  }),
});
console.log(`IndexNow: ${response.status} ${response.statusText} (${urls.length} URLs)`);
if (!response.ok) process.exit(1);
