import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { registerAppResource, registerAppTool, RESOURCE_MIME_TYPE } from '@modelcontextprotocol/ext-apps/server';
import { createHash, randomUUID } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { z } from 'zod';
import { stateDirectory } from './server/connection';
import type { DiffResult } from './shared/protocol';
import type { DiffDocument } from './codex/diff-document';

export function registerDiffViewer(server: McpServer, html: string, opened: Map<string, string>, readDiff: (repo: string, file: string, staged: boolean, commit?: string) => Promise<DiffResult>) {
  const uri = 'ui://git-workbench/diff.html';
  const directory = path.join(stateDirectory(), 'diff-documents', randomUUID());
  registerAppResource(server, 'Git Diff', uri, {}, async () => ({ contents: [{ uri, mimeType: RESOURCE_MIME_TYPE, text: html, _meta: { ui: { prefersBorder: false, csp: { connectDomains: [], resourceDomains: [] } }, 'openai/ui': { availableDisplayModes: ['inline', 'fullscreen'], preferredDisplayMode: 'fullscreen' } } }] }));
  registerAppTool(server, 'git_workbench_diff_viewer', {
    title: 'Git Diff', description: 'Render a Git Workbench review document in a separate native file panel. Read-only snapshot; staging stays in the Commit tool window.',
    inputSchema: { file: z.object({ name: z.string().min(1), resourceUri: z.string().min(1) }) },
    annotations: { readOnlyHint: true, openWorldHint: false },
    _meta: { ui: { resourceUri: uri }, 'openai/ui': { entrypoints: [{ type: 'file', extensions: ['.git4codex-diff'] }] } },
  }, async args => ({ content: [{ type: 'text', text: 'Git Diff' }], structuredContent: { kind: 'git-workbench-diff-file', file: args.file } }));
  server.registerTool('git_workbench_open_diff', {
    title: 'Open Diff in Editor', description: 'Create a local read-only Diff review document for an already-open repository; returns an absolute path for the native openai/files/open handler. Does not change repository files or index.',
    inputSchema: { repo: z.string(), path: z.string(), staged: z.boolean().default(false), commit: z.string().optional() },
    annotations: { readOnlyHint: true, openWorldHint: false },
  }, async args => {
    try {
      const root = opened.get(args.repo);
      if (!root) throw new Error('请先打开此连接的仓库。');
      const diff = await readDiff(args.repo, args.path, args.staged, args.commit);
      const document: DiffDocument = { kind: 'git-workbench-diff', file: args.path, repository: path.basename(root), staged: args.staged, commit: args.commit, createdAt: new Date().toISOString(), diff: { ...diff, canHunk: false } };
      await mkdir(directory, { recursive: true, mode: 0o700 });
      const key = createHash('sha256').update(JSON.stringify([args.repo, args.path, args.staged, args.commit])).digest('hex').slice(0, 24);
      const destination = path.join(directory, `${key}.git4codex-diff`);
      await writeFile(destination, JSON.stringify(document), { mode: 0o600 });
      return { content: [{ type: 'text', text: JSON.stringify({ path: destination }) }] };
    } catch (error) { return { isError: true, content: [{ type: 'text', text: String(error) }] }; }
  });
}
