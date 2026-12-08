import { mkdir, writeFile, unlink } from 'node:fs/promises';
import path from 'node:path';
import { git } from '../src/core/git';

const project = path.resolve('.test-repos', `multi-repo-demo-${Date.now()}`);
for (const name of ['frontend', 'backend']) {
  const root = path.join(project, name);
  await mkdir(root, { recursive: true });
  await git(root, ['init', '-b', 'main']);
  await git(root, ['config', 'user.name', 'Panel Test']);
  await git(root, ['config', 'user.email', 'panel@example.invalid']);
  await git(root, ['config', 'core.autocrlf', 'false']);
  await writeFile(path.join(root, 'README.md'), `# ${name}\n\nOriginal content.\n`);
  await writeFile(path.join(root, 'context.ts'), '// Project context\nexport interface Project {\n  id: string;\n  name: string;\n}\n\nexport function label(project: Project): string {\n  return project.name;\n}\n');
  await writeFile(path.join(root, 'config.json'), '{\n  "name": "Git Workbench",\n  "enabled": false\n}\n');
  const examples = {
    'src/utils/format.js': '// Format project names\nexport function format(name) {\n  return name.trim();\n}\n',
    'src/Main.java': 'public class Main {\n  public String name() { return "workbench"; }\n}\n',
    'styles/app.css': '.panel {\n  padding: 8px;\n}\n',
    'config/settings.yaml': 'project: workbench\nrefresh: 10\n',
    'obsolete.txt': 'Old configuration\n',
  };
  for (const [file, content] of Object.entries(examples)) { await mkdir(path.dirname(path.join(root, file)), { recursive: true }); await writeFile(path.join(root, file), content); }
  await git(root, ['add', '.']); await git(root, ['commit', '-m', `Initialize ${name}`]);
  const remote = path.join(root, '.git', 'demo-origin.git');
  await git(root, ['init', '--bare', remote]);
  await git(root, ['remote', 'add', 'origin', remote]);
  await git(root, ['push', '-u', 'origin', 'main']);
  await git(root, ['commit', '--allow-empty', '-m', 'Review project update']);
  for (const branch of ['dev', 'release/0.5', 'release/0.6', 'feature/branch-tree', 'feature/syntax-highlighting', 'backup/before-update', 'codex/worktree-support', 'codex/loading-progress', 'codex/git-safety']) await git(root, ['branch', branch]);
  await git(root, ['update-ref', 'refs/remotes/origin/dev', 'HEAD']);
  await writeFile(path.join(root, 'README.md'), `# ${name}\n\nChanges in ${name} only.\n`);
  await writeFile(path.join(root, 'context.ts'), '// Project context\nexport interface Project {\n  id: string;\n  name: string;\n  branch?: string;\n}\n\nexport function label(project: Project): string {\n  const branch = project.branch ?? "main";\n  return `${project.name} · ${branch}`;\n}\n');
  await writeFile(path.join(root, 'config.json'), '{\n  "name": "Git Workbench",\n  "enabled": true\n}\n');
  await writeFile(path.join(root, 'src/utils/format.js'), '// Format project names\nexport function format(name) {\n  const label = name.trim();\n  return label || "Untitled";\n}\n');
  await writeFile(path.join(root, 'styles/app.css'), '.panel {\n  padding: 12px;\n}\n');
  await writeFile(path.join(root, 'config/settings.yaml'), 'project: workbench\nrefresh: 5\n');
  await unlink(path.join(root, 'obsolete.txt'));
  await writeFile(path.join(root, 'src/loader.py'), '# Load a project\ndef load(path):\n    return {"path": path}\n');
  await git(root, ['add', 'styles/app.css']);
}
await mkdir('.runtime', { recursive: true });
await writeFile('.runtime/demo-path.txt', project);
console.log(project);
