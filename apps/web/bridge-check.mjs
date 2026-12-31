// SPDX-License-Identifier: GPL-3.0-only
// The opt-in Android bridge test passes its synthetic export on standard input.
import {readFileSync} from 'node:fs';
import {once} from 'node:events';
import assert from 'node:assert/strict';
import {chromium} from 'playwright';
import {preview} from './server.mjs';

const buffer = readFileSync(0);
const server = preview().listen(0, '127.0.0.1');
await once(server, 'listening');
let browser;
try {
  browser = await chromium.launch({chromiumSandbox:true});
  const page = await browser.newPage();
  page.setDefaultTimeout(10000);
  await page.goto('http://127.0.0.1:' + server.address().port);
  await page.getByText('Available offline').waitFor();
  await page.context().setOffline(true);
  await page.reload();
  await page.getByText('Available offline').waitFor();
  let requests = 0;
  page.on('request', () => requests++);
  const before = await page.evaluate(() => caches.keys());
  await page.locator('input').setInputFiles({
    name:'android.bin', mimeType:'application/octet-stream', buffer
  });
  await page.locator('output[data-result=paired]').waitFor();
  await page.getByText('Clear result').click();
  assert.equal(await page.locator('output').textContent(), '');
  assert.equal(await page.locator('input').inputValue(), '');
  assert.deepEqual(await page.evaluate(() => caches.keys()), before);
  assert.equal(requests, 0);
} finally {
  server.close();
  await browser?.close();
}
