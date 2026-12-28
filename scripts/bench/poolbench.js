// What a package manager does to resolve: small files stat'd, read, written and renamed one await at a
// time and a few at once, through Node's thread pool.
const fs = require('fs/promises'), path = require('path');
const root = path.join(process.argv[2] || '/tmp', 'poolbench-js');
const N = 300;
async function each(name, flight, f) {
  const t = process.hrtime.bigint();
  let k = 0;
  await Promise.all(Array.from({length: flight}, async () => { while (k < N) await f(k++); }));
  console.log(`${name.padEnd(8)} in flight ${flight}  ${(Number(process.hrtime.bigint() - t) / N / 1e3).toFixed(1).padStart(7)} us each`);
}
(async () => {
  await fs.rm(root, {recursive: true, force: true});
  for (let d = 0; d < 20; d++) await fs.mkdir(path.join(root, `p${d}`), {recursive: true});
  const f = k => path.join(root, `p${k % 20}`, `package-${k}.json`);
  for (const flight of [1, 8]) {
    await each('write', flight, async k => { await fs.writeFile(f(k) + '.tmp', JSON.stringify({name: `p${k}`, k})); await fs.rename(f(k) + '.tmp', f(k)); });
    for (let r = 0; r < 3; r++) await each('stat', flight, k => fs.stat(f(k)));
    for (let r = 0; r < 3; r++) await each('read', flight, async k => JSON.parse(await fs.readFile(f(k), 'utf8')));
    await each('unlink', flight, k => fs.unlink(f(k)));
  }
})();
