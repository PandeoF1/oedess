// Puts the site together: docs/, with the changelogs written into the page.
//   node tools/site.mjs [folder]      target/site by default
// SITE_URL, if it is set, is the address it will have.
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = new URL('../', import.meta.url);
const read = f => readFileSync(new URL(f, root), 'utf8').replace(/\r\n/g, '\n');
const out = pathToFileURL(resolve(fileURLToPath(root), process.argv[2] ?? 'target/site') + '/');

const escape = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const inline = s => escape(s).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`(.+?)`/g, '<code>$1</code>');

/** The few forms our changelogs are written in. Anything else stops the build rather than coming out wrong. */
function history(file, lang) {
  const day = d => new Date(`${d}T12:00:00Z`).toLocaleDateString(lang, { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });
  // What has no number yet cannot be downloaded: the site says nothing of it.
  const versions = read(file).split(/^## /m).slice(1).filter(v => !/^(Next|Prochaine version)\n/.test(v));
  return versions.map((v, i) => {
    const [head, ...lines] = v.trim().split('\n');
    const [, number, date] = head.match(/^(\d+\.\d+\.\d+) - (\d{4}-\d\d-\d\d)$/) ?? (() => { throw new Error(`${file}: ${head}`); })();
    let html = '', list = false;
    const end = () => { if (list) html += '</ul></div>'; list = false; };
    for (const l of lines.filter(Boolean)) {
      if (l.startsWith('### ')) { end(); html += `<div class="group"><h4>${inline(l.slice(4))}</h4><ul>`; list = true; }
      else if (l.startsWith('- ') && list) html += `<li>${inline(l.slice(2))}</li>`;
      else if (!list) html += `<p>${inline(l)}</p>`;
      else throw new Error(`${file}: ${l}`);
    }
    end();
    return `<details${i ? '' : ' open'} data-version="${number}"><summary><h3>${number}</h3><time datetime="${date}">${day(date)}</time><span class="state"></span></summary>${html}</details>`;
  }).join('\n');
}

const site = (process.env.SITE_URL ?? '').replace(/\/*$/, '/').replace(/^\/$/, '');
let page = read('docs/index.html').replace('{{site}}', () => escape(site));
for (const [mark, text] of [
  ['<!-- history:en -->', history('CHANGELOG.md', 'en-GB')],
  ['<!-- history:fr -->', history('docs/CHANGELOG.fr.md', 'fr-FR')],
]) {
  if (!page.includes(mark)) throw new Error(`docs/index.html has no ${mark}`);
  page = page.replace(mark, () => text);
}

// Emptied rather than deleted: a server may be showing it.
mkdirSync(out, { recursive: true });
for (const f of readdirSync(out)) rmSync(new URL(f, out), { recursive: true });
cpSync(new URL('docs/img', root), new URL('img', out), { recursive: true });
cpSync(new URL('assets/logo.svg', root), new URL('logo.svg', out));
cpSync(new URL('assets/oedess.ico', root), new URL('favicon.ico', out));
writeFileSync(new URL('index.html', out), page);
