import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const pkg = JSON.parse(await readFile('package.json', 'utf8'));
assert.match(pkg.version, /^\d+\.\d+\.\d+$/);
assert.equal(process.env.RELEASE_TAG ?? `v${pkg.version}`, `v${pkg.version}`, 'Tag and package version differ');
assert.equal(JSON.parse(await readFile('package-lock.json', 'utf8')).packages[''].version, pkg.version);
assert.equal(JSON.parse(await readFile('adapters/codex/plugin.json', 'utf8')).version, pkg.version);
for (const file of ['src/mcp.ts', 'src/codex/panel.tsx', 'src/codex/diff-panel.tsx', 'src/server/http.ts']) {
  assert.ok((await readFile(file, 'utf8')).includes(`version: '${pkg.version}'`), `Version mismatch: ${file}`);
}
console.log(`Verified release version v${pkg.version}`);
