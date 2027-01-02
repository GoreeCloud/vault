// SPDX-License-Identifier: GPL-3.0-only
export async function inspect(file) {
  if (!Number.isSafeInteger(file.size) || file.size < 9) return 'invalid';
  const head = new DataView(await file.slice(0, 9).arrayBuffer());
  if (head.byteLength !== 9 || Array.from('GCVBACK', (c,i) =>
    head.getUint8(i) === c.charCodeAt(0)).includes(false)) return 'unknown';
  if (head.getUint8(7) !== 1) return 'version';
  const count = head.getUint8(8);
  if (count !== 1 && count !== 2) return 'invalid';
  const start = 9 + 9 * count;
  if (file.size < start) return 'invalid';
  const table = new DataView(await file.slice(9,start).arrayBuffer());
  if (table.byteLength !== start-9) return 'invalid';
  let expected = BigInt(start);
  for (let i = 0; i < count; i++) {
    const length = table.getBigUint64(i*9+1,true);
    if (!length || table.getUint8(i*9) !== i+1) return 'invalid';
    expected += length;
  }
  if (expected !== BigInt(file.size)) return 'invalid';
  return count === 2 ? 'paired' : 'single';
}
