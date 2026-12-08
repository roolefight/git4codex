import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { registerRevealTool, resolveRevealTarget } from '../src/codex/reveal';

test('reveal locates literal files/directories and falls back within the selected worktree', async t => {
  const base = path.resolve('.test-repos'); await mkdir(base, { recursive: true });
  const directory = await mkdtemp(path.join(base, 'reveal-'));
  t.after(async () => { assert(directory.startsWith(base + path.sep)); await rm(directory, { recursive: true, force: true }); });
  const root = await realpath(directory);
  await mkdir(path.join(root, '目录 & spaces'));
  const filename = '目录 & spaces/a,b (test).ts';
  await writeFile(path.join(root, filename), 'export const value = 1;\n');
  assert.deepEqual(await resolveRevealTarget(root, filename), { path: path.join(root, filename), select: true, fallback: false });
  assert.deepEqual(await resolveRevealTarget(root, '目录 & spaces/'), { path: path.join(root, '目录 & spaces'), select: true, fallback: false });
  assert.deepEqual(await resolveRevealTarget(root, '目录 & spaces/deleted/deep.ts'), { path: path.join(root, '目录 & spaces'), select: false, fallback: true });
  assert.deepEqual(await resolveRevealTarget(root, 'missing/deep.ts'), { path: root, select: false, fallback: true });
  for (const invalid of ['../outside', '..\\outside', '.. /outside', 'a/.. /b', '/etc', 'C:\\Windows', 'C:relative', '\\\\server\\share', 'https://example.com', 'file:stream', 'a\0b', 'a/../b']) await assert.rejects(resolveRevealTarget(root, invalid), /相对路径/);
  const outside = path.join(root, 'outside');
  const worktree = path.join(root, 'worktree');
  await mkdir(outside); await mkdir(worktree);
  await writeFile(path.join(outside, 'file.ts'), 'external');
  await symlink(outside, path.join(worktree, 'linked'), process.platform === 'win32' ? 'junction' : 'dir');
  await assert.rejects(resolveRevealTarget(worktree, 'linked/file.ts'), /仓库之外/);
  await assert.rejects(resolveRevealTarget(worktree, 'linked/missing/file.ts'), /仓库之外/);
  assert.equal((await resolveRevealTarget(worktree, 'linked')).select, true, 'Selecting the link itself does not traverse it');
});

test('reveal MCP refuses a repository from another connection before launching Explorer', async t => {
  const server = new McpServer({ name: 'reveal-test', version: '1' });
  registerRevealTool(server, new Map());
  const client = new Client({ name: 'reveal-client', version: '1' });
  const [a, b] = InMemoryTransport.createLinkedPair();
  await server.connect(a); await client.connect(b);
  t.after(async () => { await client.close(); await server.close(); });
  const result = await client.callTool({ name: 'git_workbench_reveal', arguments: { repo: 'foreign-repo', path: 'file.ts' } });
  assert.equal(result.isError, true);
  assert.match(JSON.stringify(result.content), /请先打开当前会话/);
});
