// SPDX-License-Identifier: GPL-3.0-only
import {createServer} from 'node:http';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {buildSync} from 'esbuild';

const read = path => readFileSync(new URL(path, import.meta.url));
const script = buildSync({
  entryPoints: [fileURLToPath(new URL('app.jsx', import.meta.url))],
  bundle: true, minify: true, write: false, legalComments: 'inline'
}).outputFiles[0].contents;
const assets = new Map([
  ['/', ['text/html; charset=utf-8', read('index.html')]],
  ['/app.js', ['text/javascript', script]],
  ['/vault.css', ['text/css', read('vault.css')]],
  ['/vault.svg', ['image/svg+xml', read('../linux/ui/art/app-icon.svg')]],
  ['/manifest.webmanifest', ['application/manifest+json', read('manifest.webmanifest')]]
]);
const hash = createHash('sha256');
for (const [path, [type, body]] of assets) hash.update(path).update(type).update(body);
const worker = read('worker.js');
const version = hash.update(worker).digest('hex');
const paths = JSON.stringify([...assets.keys()]);
const digests = JSON.stringify([...assets.values()].map(([,body]) =>
  'sha256-'+createHash('sha256').update(body).digest('base64')));
assets.set('/worker.js', ['text/javascript',
  "const paths="+paths+", digests="+digests+", cacheName='vault-preview-"+version+"';\n"+worker]);

export function preview({fixtureRead} = {}) {
  const server = createServer({maxHeaderSize: 8192, requestTimeout: 5000}, (req, res) => {
    const h = req.headers;
    res.setHeader('Cache-Control','no-store');
    res.setHeader('X-Content-Type-Options','nosniff');
    res.setHeader('Referrer-Policy','no-referrer');
    res.setHeader('Cross-Origin-Resource-Policy','same-origin');
    res.setHeader('Content-Security-Policy',
      "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; manifest-src 'self'; worker-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'");
    const host = '127.0.0.1:'+server.address().port;
    if (h.host !== host || (h.origin && h.origin !== 'http://'+host) ||
        (h['sec-fetch-site'] && !['same-origin','none'].includes(h['sec-fetch-site']))) {
      return res.writeHead(403).end();
    }
    const api = fixtureRead && req.url === '/api/v1/backup-capabilities';
    if ((!api && h.authorization !== undefined) || h.range !== undefined) {
      return res.writeHead(400, {Connection:'close'}).end();
    }
    if (!['GET','HEAD'].includes(req.method) || h['transfer-encoding'] || Number(h['content-length'] || 0)) {
      return res.writeHead(405, {Connection:'close', Allow:'GET, HEAD'}).end();
    }
    if (api) {
      if (req.method !== 'GET') return res.writeHead(405, {Allow:'GET'}).end();
      return fixtureRead(req,res).catch(()=>res.destroy());
    }
    const asset = assets.get(req.url);
    if (!asset) return res.writeHead(404).end();
    res.writeHead(200, {'Content-Type':asset[0], 'Content-Length':asset[1].length});
    res.end(req.method === 'GET' ? asset[1] : undefined);
  });
  server.maxConnections = 16;
  server.setTimeout(5000);
  return server;
}

if (import.meta.main) preview().listen(4179,'127.0.0.1',()=>console.log('http://127.0.0.1:4179'));
