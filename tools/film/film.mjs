// The film of the site: real panels, cut out as pieces of glass and moved in space.
//   node tools/film/film.mjs [path of oedess.exe]
// Draws them with `--preview`, over black and over white, then serves the page that makes the film. Open it in a browser with a
// graphics card and H.264: http://localhost:8791/?record records docs/img/film.mp4 and its picture. Nothing leaves this computer.
import { execFile } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { deflateSync } from 'node:zlib';

const root = fileURLToPath(new URL('../../', import.meta.url)), here = p => resolve(root, p);
const exe = resolve(process.argv[2] ?? here('target/release/oedess.exe')), dir = here('target/film');
mkdirSync(dir, { recursive: true });

/** A picture of one shade of grey. */
function flat(v, w = 640, h = 360) {
  const table = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n >>> 0; });
  const sum = b => { let c = ~0; for (const x of b) c = table[(c ^ x) & 255] ^ (c >>> 8); return ~c >>> 0; };
  const chunk = (name, d) => { const b = Buffer.alloc(12 + d.length); b.writeUInt32BE(d.length); b.write(name, 4); d.copy(b, 8); b.writeUInt32BE(sum(b.subarray(4, 8 + d.length)), 8 + d.length); return b; };
  const head = Buffer.alloc(13); head.writeUInt32BE(w); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  const rows = Buffer.alloc((w * 3 + 1) * h, v); for (let y = 0; y < h; y++) rows[y * (w * 3 + 1)] = 0;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]);
}

const search = q => ['--scene', 'search', '--query', q, '--size', '1280x960', '--scale', '2'];
const window_ = s => ['--scene', s, '--size', '1280x860', '--scale', '1.6'], panel = s => ['--scene', s, '--size', '1280x860', '--scale', '2'];
const scenes = {
  desk: ['--scene', 'none', '--size', '1600x900', '--scale', '2', '--pointer', '0.45'],
  widgets: ['--scene', 'none', '--widgets', 'on', '--size', '1600x900', '--scale', '1.25'],
  control: ['--scene', 'control', '--size', '1280x900', '--scale', '2'],
  s0: ['--scene', 'launcher', '--size', '1280x960', '--scale', '2'], s1: search('n'), s2: search('no'), s3: search('not'), s4: search('note'),
  terminal: window_('terminal'), files: window_('files'), songs: window_('songs'), servers: window_('servers'),
  timer: [...panel('timer'), '--query', 'going'], call: panel('call'), bt: panel('bluetooth'), cal: panel('calendar'),
};
const jobs = [['wall', ['--scene', 'wallpaper', '--size', '1920x1080', '--scale', '1.5']]];
for (const [shade, v] of [['black', 0], ['white', 255]]) {
  await writeFile(`${dir}/${shade}.png`, flat(v));
  for (const [name, args] of Object.entries(scenes)) jobs.push([`${name}-${shade}`, [...args, '--wallpaper', `${dir}/${shade}.png`]]);
}
await Promise.all(Array.from({ length: 5 }, async () => { for (let j; (j = jobs.pop());) await promisify(execFile)(exe, ['--preview', `${dir}/${j[0]}.png`, '--lang', 'en', ...j[1]]); }));

const types = { html: 'text/html; charset=utf-8', png: 'image/png', svg: 'image/svg+xml', mp4: 'video/mp4' };
const kept = { '/film.mp4': 'docs/img/film.mp4', '/film.jpg': 'docs/img/film.jpg', '/look.png': 'target/film/look.png' };
createServer(async (q, r) => {
  const { pathname } = new URL(q.url, 'http://x');
  if (q.method === 'POST') {
    if (!kept[pathname]) return r.writeHead(404).end();
    const all = []; for await (const c of q) all.push(c);
    await writeFile(here(kept[pathname]), Buffer.concat(all));
    return r.end('ok');
  }
  const name = pathname.match(/^\/a\/([\w-]+\.png)$/)?.[1];
  const file = pathname === '/' ? here('tools/film/film.html') : pathname === '/a/logo.svg' ? here('assets/logo.svg') : name ? `${dir}/${name}` : kept[pathname] && here(kept[pathname]);
  const body = file && await readFile(file).catch(() => null);
  if (!body) return r.writeHead(404).end();
  r.writeHead(200, { 'content-type': types[file.split('.').pop()] ?? 'application/octet-stream', 'cache-control': 'no-store' }).end(body);
}).listen(8791, '127.0.0.1', () => console.log('http://localhost:8791/?record'));
