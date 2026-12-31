// SPDX-License-Identifier: GPL-3.0-only
// The bridge supplies a synthetic export on stdin. Never pass a user's file.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {once} from 'node:events';
import {chromium} from 'playwright';
import {preview} from './server.mjs';

const expected = process.argv[2];
assert.ok(['single','paired'].includes(expected));
const bytes = readFileSync(0);
const server = preview().listen(0,'127.0.0.1');
await once(server,'listening');
let browser;
try {
  browser = await chromium.launch({chromiumSandbox:true});
  const page = await browser.newPage({viewport:{width:390,height:844}});
  page.setDefaultTimeout(8000);
  await page.goto('http://127.0.0.1:'+server.address().port);
  await page.getByText('Available offline').waitFor();
  await page.context().setOffline(true);
  await page.reload();
  await page.getByText('Available offline').waitFor();
  const before = await page.evaluate(() => caches.keys());
  let requests = 0;
  page.on('request',()=>requests++);
  for (const [buffer,kind] of [[bytes,expected],[bytes.subarray(0,-1),'invalid']]) {
    const picker = page.waitForEvent('filechooser');
    await page.getByText('Choose a backup').click();
    await (await picker).setFiles({name:'sample.bin',mimeType:'application/octet-stream',buffer});
    await page.locator('output[data-result='+kind+']').waitFor();
    await page.getByText('Clear result').click();
    assert.equal(await page.locator('output').textContent(),'');
  }
  assert.equal(await page.locator('input').inputValue(),'');
  assert.deepEqual(await page.evaluate(() => caches.keys()),before);
  assert.equal(requests,0);
} finally {
  bytes.fill(0);
  await browser?.close();
  server.close();
}
