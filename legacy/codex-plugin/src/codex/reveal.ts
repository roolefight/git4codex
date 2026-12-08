import { spawn } from 'node:child_process';
import { lstat, realpath, stat } from 'node:fs/promises';
import path from 'node:path';
import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { z } from 'zod';

export async function resolveRevealTarget(repository: string, relative: string) {
  if (!relative || path.win32.isAbsolute(relative) || path.posix.isAbsolute(relative) || /[\x00-\x1f:<>"|?*]/.test(relative) || relative.split(/[\\/]/).some(part => /^\.{1,2} *$/.test(part))) throw new Error('只能显示当前仓库内的相对路径。');
  const root = await realpath(repository);
  const inside = (candidate: string) => {
    const remainder = path.relative(root, candidate);
    return !path.isAbsolute(remainder) && remainder !== '..' && !remainder.startsWith('..' + path.sep);
  };
  const target = path.resolve(root, relative);
  if (!inside(target)) throw new Error('路径超出当前仓库。');
  for (let candidate = target; inside(candidate); candidate = path.dirname(candidate)) {
    const info = await (candidate === target ? lstat(candidate) : stat(candidate)).catch((error: NodeJS.ErrnoException) => {
      if (error.code === 'ENOENT' || error.code === 'ENOTDIR') return undefined;
      throw error;
    });
    if (!info) continue;
    const select = candidate === target && candidate !== root;
    if (!select && !info.isDirectory()) continue;
    // Select a symlink itself, but never traverse a directory link outside this repo.
    const directory = await realpath(select ? path.dirname(candidate) : candidate);
    if (!inside(directory)) throw new Error('目录链接指向当前仓库之外，已停止打开。');
    return { path: select ? path.join(directory, path.basename(candidate)) : directory, select, fallback: candidate !== target };
  }
  throw new Error('仓库目录已不存在，请刷新后重试。');
}

export async function revealInExplorer(repository: string, relative: string) {
  if (process.platform !== 'win32') throw new Error('此版本的文件资源管理器入口仅支持 Windows。');
  const target = await resolveRevealTarget(repository, relative);
  const systemRoot = process.env.SystemRoot;
  if (!systemRoot || !path.isAbsolute(systemRoot)) throw new Error('未找到 Windows 文件资源管理器。');
  await new Promise<void>((resolve, reject) => {
    const child = spawn(path.join(systemRoot, 'explorer.exe'), target.select ? ['/select,', target.path] : [target.path], { shell: false, stdio: 'ignore' });
    child.once('error', reject);
    // Explorer delegates to the desktop process; its exit code is not a display result.
    child.once('spawn', () => { child.unref(); resolve(); });
  });
  return target;
}

export function registerRevealTool(server: McpServer, opened: ReadonlyMap<string, string>) {
  server.registerTool('git_workbench_reveal', {
    title: '在文件资源管理器中显示',
    description: 'On explicit user request, show a file or directory in Windows Explorer. Uses a repository already opened in this connection. Missing paths open their nearest existing parent within that repository. Does not execute the selected file or change Git state.',
    inputSchema: { repo: z.string(), path: z.string().min(1) },
    annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false },
  }, async args => {
    try {
      const root = opened.get(args.repo);
      if (!root) throw new Error('请先打开当前会话的仓库。');
      return { content: [{ type: 'text', text: JSON.stringify(await revealInExplorer(root, args.path)) }] };
    } catch (error) { return { isError: true, content: [{ type: 'text', text: String(error) }] }; }
  });
}
