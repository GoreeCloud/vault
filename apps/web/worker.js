// SPDX-License-Identifier: GPL-3.0-only
// A new worker must finish installation and wait for the previous windows to close.
self.addEventListener('install', event => event.waitUntil((async () => {
  const existing = await caches.has(cacheName);
  const cache = await caches.open(cacheName);
  try {
    await cache.addAll(paths.map((path,i) =>
      new Request(path, {integrity:digests[i], cache:'no-store', credentials:'omit', redirect:'error'})
    ));
  } catch (error) {
    // addAll is atomic, but opening a new cache already created its name.
    if (!existing) await caches.delete(cacheName);
    throw error;
  }
})()));
self.addEventListener('activate', event => event.waitUntil((async () => {
  for (const key of await caches.keys()) {
    if (/^vault-preview-[0-9a-f]{64}$/.test(key) && key !== cacheName) await caches.delete(key);
  }
  await self.clients.claim();
})()));
self.addEventListener('fetch', event => {
  const url = new URL(event.request.url);
  if (event.request.method !== 'GET' || url.origin !== location.origin ||
      !paths.some(path => new URL(path,location.origin).href === url.href)) return;
  if (event.request.headers.has('authorization') || event.request.headers.has('range')) {
    event.respondWith(Response.error());
    return;
  }
  event.respondWith(caches.open(cacheName).then(async cache =>
    (await cache.match(event.request)) || Response.error()));
});
