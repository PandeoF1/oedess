// Draws assets/logo*.svg into the icon of the program and the pictures of the installer.
// Needs Playwright with Chromium: node tools/logo.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright');

const dir = new URL('../assets/', import.meta.url);
const svg = { large: readFileSync(new URL('logo.svg', dir), 'utf8'), small: readFileSync(new URL('logo-small.svg', dir), 'utf8') };
const browser = await chromium.launch();
const page = await browser.newPage();

async function draw(w, h, body, background = 'transparent') {
  await page.setViewportSize({ width: w, height: h });
  await page.setContent(`<style>*{margin:0}body{width:${w}px;height:${h}px;background:${background};display:grid;place-items:center}svg{display:block}</style>${body}`);
  return page.screenshot({ omitBackground: true });
}
const at = (side, kind = side <= 40 ? 'small' : 'large') => svg[kind].replace('<svg ', `<svg width="${side}" height="${side}" `);

// Windows picks the closest size: these are the ones it asks for between 100 % and 400 %.
const sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
const pictures = [];
for (const s of sizes) pictures.push(await draw(s, s, at(s)));
const head = Buffer.alloc(6 + 16 * sizes.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(sizes.length, 4);
let offset = head.length;
sizes.forEach((s, i) => {
  const e = 6 + 16 * i;
  head.writeUInt8(s % 256, e);
  head.writeUInt8(s % 256, e + 1);
  head.writeUInt16LE(1, e + 4);
  head.writeUInt16LE(32, e + 6);
  head.writeUInt32LE(pictures[i].length, e + 8);
  head.writeUInt32LE(offset, e + 12);
  offset += pictures[i].length;
});
writeFileSync(new URL('oedess.ico', dir), Buffer.concat([head, ...pictures]));
writeFileSync(new URL('logo.png', dir), await draw(512, 512, at(512)));
await browser.close();
