// SPDX-License-Identifier: GPL-3.0-only
import test from 'node:test';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {once} from 'node:events';
import {request} from 'node:http';
import {chromium} from 'playwright';
import {preview} from './server.mjs';
import {inspect} from './inspect.mjs';

function sample(n) {
  const bytes = Buffer.alloc(9+10*n);
  bytes.write('GCVBACK');
  bytes[7]=1;
  bytes[8]=n;
  for(let i=0;i<n;i++) {
    bytes[9+i*9]=i+1;
    bytes[10+i*9]=1;
  }
  return bytes;
}
test('portable exports and invalid tables', async () => {
  const pair=sample(2);
  const check = bytes => inspect(new Blob([bytes]));
  assert.equal(await check(sample(1)),'single');
  assert.equal(await check(pair),'paired');
  assert.equal(await check(Buffer.from('SQLite format 3')),'unknown');
  for(let i=0;i<pair.length;i++) assert.equal(await check(pair.subarray(0,i)),'invalid');
  for(const [offset,value] of [[7,2],[8,0],[8,3],[9,2],[18,1],[26,255],[10,0],[19,0]]) {
    const bad=Buffer.from(pair);
    bad[offset]=value;
    assert.equal(await check(bad),offset===7?'version':'invalid');
  }
  assert.equal(await check(Buffer.concat([pair,Buffer.alloc(1)])),'invalid');
  const reads=[];
  await inspect({size:pair.length,slice:(a,b)=>{reads.push([a,b]);return new Blob([pair.subarray(a,b)]);}});
  assert.deepEqual(reads,[[0,9],[9,27]]);
});

async function serve(t) {
  const server=preview().listen(0,'127.0.0.1');
  await once(server,'listening');
  t.after(()=>server.close());
  return 'http://127.0.0.1:'+server.address().port;
}
test('only the static shell is served',async t=>{
  const url=await serve(t);
  const root=await fetch(url);
  assert.match(root.headers.get('content-security-policy'),/frame-ancestors 'none'/);
  assert.equal(root.headers.get('cache-control'),'no-store');
  for(const path of ['/package.json','/server.mjs','/?private','/api','/app.js?a']) {
    assert.equal((await fetch(url+path)).status,404);
  }
  assert.equal((await fetch(url,{method:'POST'})).status,405);
  assert.equal((await fetch(url,{headers:{Origin:'https://example.invalid'}})).status,403);
  for (const headers of [{Range:'bytes=0-3'}, {Authorization:'synthetic'}]) {
    assert.equal((await fetch(url,{headers})).status,400);
  }
  const req=request(url,{headers:{Host:'example.invalid'}});
  req.end();
  const [response]=await once(req,'response');
  response.resume();
  assert.equal(response.statusCode,403);
});
function nativeSamples(t) {
  const cwd = mkdtempSync(join(tmpdir(), 'vault-web-'));
  t.after(() => rmSync(cwd, {recursive:true, force:true}));
  const source = fileURLToPath(new URL('fixture.rs', import.meta.url));
  const executable = join(cwd, 'fixture');
  execFileSync('rustc', ['+1.99.1', '--edition=2024', '-Dwarnings', source, '-o', executable], {cwd});
  execFileSync(executable, [], {cwd});
  return [1,2].map(n => readFileSync(join(cwd, 'sample-'+n)));
}

test('offline reload, file selection and reset',async t=>{
  const url=await serve(t);
  const [single, paired] = nativeSamples(t);
  const browser=await chromium.launch({chromiumSandbox:true});
  try {
    for(const [width,colorScheme] of [[360,'dark'],[1280,'light']]) {
      const page=await browser.newPage({viewport:{width,height:820},colorScheme});
      page.setDefaultTimeout(6000);
      await page.goto(url);
      await page.getByText('Available offline').waitFor();
      await page.reload();
      assert.ok(await page.evaluate(()=>!!navigator.serviceWorker.controller));
      await page.context().setOffline(true);
      await page.reload();
      await page.getByText('Available offline').waitFor();
      const paths=await page.evaluate(async () => {
        const keys=await caches.keys();
        const cache=await caches.open(keys.find(k=>k.startsWith('vault-preview-')));
        return (await cache.keys()).map(r=>new URL(r.url).pathname).sort();
      });
      assert.deepEqual(paths,['/','/app.js','/manifest.webmanifest','/vault.css','/vault.svg']);
      for (const headers of [{Range:'bytes=0-3'}, {Authorization:'synthetic'}]) {
        assert.equal(await page.evaluate(h=>fetch('/app.js',{headers:h})
          .then(()=>false,()=>true),headers),true);
      }
      const requests=[];
      page.on('request',r=>requests.push(r.url()));
      for(const [buffer,expected] of [
        [paired,'paired'], [single,'single'], [sample(0),'invalid'],
        [paired.subarray(0,paired.length-1),'invalid'], [paired,'paired']
      ]) {
        await page.locator('input').setInputFiles({name:'sample.bin',mimeType:'application/octet-stream',buffer});
        await page.locator('output[data-result='+expected+']').waitFor();
        assert.equal(await page.locator('input').inputValue(),'');
        assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);
        await page.getByText('Clear result').click();
      }
      assert.deepEqual(requests,[]);
      await page.close();
    }
  } finally { await browser.close(); }
});

test('an inconsistent shell cannot become an offline version', async t => {
  const server=preview();
  // Simulate a different stylesheet arriving after the worker was generated.
  server.prependListener('request',(req,res)=>{
    if(req.url !== '/vault.css') return;
    const end=res.end.bind(res);
    res.end=bytes=>end(Buffer.alloc(bytes.length,32));
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  t.after(()=>server.close());
  const browser=await chromium.launch({chromiumSandbox:true});
  try {
    const page=await browser.newPage();
    await page.goto('http://127.0.0.1:'+server.address().port);
    await page.getByText('Offline access unavailable').waitFor({timeout:6000});
    assert.equal(await page.evaluate(async()=>!!(await navigator.serviceWorker.getRegistration())?.active),false);
    assert.equal(await page.evaluate(async()=>!!(await caches.match('/'))),false);
  } finally { await browser.close(); }
});

test('a failed update keeps the installed app usable offline', async t => {
  const server = preview();
  let updating = false;
  let mismatches = 0;
  // Simulate a new worker and an incomplete rollout on the same origin.
  server.prependListener('request', (req, res) => {
    if (!updating) return;
    const end = res.end.bind(res);
    if (req.url === '/worker.js') {
      res.end = text => end(text.replace(/vault-preview-[a-f0-9]{64}/,
        'vault-preview-' + 'f'.repeat(64)));
    } else if (req.url === '/vault.css') {
      res.end = bytes => {
        mismatches++;
        return end(Buffer.alloc(bytes.length, 32));
      };
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => server.close());
  const browser = await chromium.launch({chromiumSandbox:true});
  try {
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    const base = 'http://127.0.0.1:' + server.address().port;
    await page.goto(base + '/vault.svg');
    await page.evaluate(async () => {
      await caches.open('vault-preview-unrelated');
      await caches.open('vault-preview-' + '0'.repeat(64));
    });
    await page.goto(base);
    await page.getByText('Available offline').waitFor();
    await page.reload();
    await page.waitForFunction(async () => !(await caches.has('vault-preview-' + '0'.repeat(64))));
    const original = await page.evaluate(() => caches.keys());
    assert.equal(original.length, 2);
    assert.ok(original.includes('vault-preview-unrelated'));
    updating = true;
    await page.evaluate(async () => {
      const registration = await navigator.serviceWorker.ready;
      registration.addEventListener('updatefound', () => {
        const candidate = registration.installing;
        candidate.addEventListener('statechange', () => {
          window.candidateState = candidate.state;
        });
      }, {once:true});
      await registration.update();
    });
    await page.waitForFunction(() => window.candidateState === 'redundant');
    assert.ok(mismatches > 0);
    await page.context().setOffline(true);
    await page.reload();
    await page.getByText('Available offline').waitFor();
    await page.locator('input').setInputFiles({
      name:'sample.bin', mimeType:'application/octet-stream', buffer:sample(2)
    });
    await page.locator('output[data-result=paired]').waitFor();
    assert.deepEqual(await page.evaluate(() => caches.keys()), original);
  } finally {
    await browser.close();
  }
});
