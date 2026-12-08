import { useMemo, useRef, useState } from 'react';
import { ChevronDownIcon, ChevronRightIcon, MinusIcon, PlusIcon } from '@radix-ui/react-icons';
import type { FileChange } from '../shared/protocol';
import { FileIcon } from './FileIcon';

interface Props {
  files: FileChange[]; selected: string; staged: boolean; grouped: boolean; expanded: boolean; busy: boolean;
  onSelect: (path: string) => void;
  onStage: (paths: string[]) => void;
  onShowDiff: (path: string) => void;
  onOpen?: (path: string) => void;
  onReveal?: (path: string) => void;
}
interface Node { path: string; name: string; depth: number; files: FileChange[]; file?: FileChange }
const statuses: Record<string, string> = { M: '已修改', A: '已新增', D: '已删除', R: '已重命名', C: '已复制', U: '未跟踪', '!': '存在冲突', T: '类型变更' };

export function FileTree(props: Props) {
  const [toggled, setToggled] = useState<Set<string>>(new Set());
  const [menu, setMenu] = useState<{ node: Node; x: number; y: number }>();
  const tree = useRef<HTMLDivElement>(null);
  const nodes = useMemo(() => {
    const result: Node[] = [];
    const visit = (files: FileChange[], prefix: string, depth: number) => {
      const directories = [...new Set(files.flatMap(file => file.path.slice(prefix.length).includes('/') ? [file.path.slice(prefix.length).split('/')[0]] : []))].sort((a, b) => a.localeCompare(b));
      if (props.grouped) directories.forEach(name => {
        const path = prefix + name + '/';
        const children = files.filter(file => file.path.startsWith(path));
        result.push({ path, name, depth, files: children });
        if (props.expanded !== toggled.has(path)) visit(children, path, depth + 1);
      });
      files.filter(file => !props.grouped || !file.path.slice(prefix.length).includes('/')).sort((a, b) => a.path.localeCompare(b.path)).forEach(file => result.push({ path: file.path, name: file.path.split('/').at(-1)!, depth, files: [file], file }));
    };
    visit(props.files, '', 1);
    return result;
  }, [props.files, props.grouped, props.expanded, toggled]);
  const toggle = (path: string) => setToggled(previous => { const next = new Set(previous); if (!next.delete(path)) next.add(path); return next; });
  const showMenu = (node: Node, x: number, y: number) => setMenu({ node, x: Math.max(4, Math.min(x, window.innerWidth - 238)), y: Math.max(4, Math.min(y, window.innerHeight - 168)) });
  const hasSelected = nodes.some(node => node.path === props.selected);
  return <div className="changes-tree" role="tree" aria-label={props.staged ? '已暂存文件' : '未暂存文件'} ref={tree}>
    {nodes.map((node, index) => {
      const status = node.file ? node.file.conflict ? '!' : node.file.index === '?' ? 'U' : props.staged ? node.file.index : node.file.worktree : '';
      const selected = !!node.file && props.selected === node.path;
      const parent = node.file && !props.grouped ? node.path.slice(0, -node.name.length).replace(/\/$/, '') : '';
      const expanded = props.expanded !== toggled.has(node.path);
      return <div key={node.path} className={`change-node ${selected ? 'selected' : ''}`}>
        <button className={`change-row status-${status}`} role="treeitem" aria-level={node.depth} aria-expanded={node.file ? undefined : expanded} aria-selected={selected} tabIndex={selected || !hasSelected && index === 0 ? 0 : -1}
          style={{ paddingLeft: 8 + (node.depth - 1) * 16 }} title={`${node.file ? statuses[status] || status : '目录'} · ${node.file?.oldPath ? `${node.file.oldPath} → ` : ''}${node.path}`}
          onClick={() => node.file ? props.onSelect(node.path) : toggle(node.path)} onDoubleClick={node.file ? () => props.onShowDiff(node.path) : undefined}
          onContextMenu={event => { event.preventDefault(); if (node.file) props.onSelect(node.path); showMenu(node, event.clientX, event.clientY); }}
          onKeyDown={event => {
            const rows = [...tree.current!.querySelectorAll<HTMLButtonElement>('.change-row')];
            const position = rows.indexOf(event.currentTarget);
            if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) { event.preventDefault(); rows[event.key === 'Home' ? 0 : event.key === 'End' ? rows.length - 1 : Math.max(0, Math.min(rows.length - 1, position + (event.key === 'ArrowDown' ? 1 : -1)))]?.focus(); }
            if (!node.file && (event.key === 'ArrowRight' && !expanded || event.key === 'ArrowLeft' && expanded)) { event.preventDefault(); toggle(node.path); }
            if (node.file && event.ctrlKey && event.key.toLowerCase() === 'd') { event.preventDefault(); props.onShowDiff(node.path); }
            if (event.key === 'ContextMenu' || event.shiftKey && event.key === 'F10') { event.preventDefault(); const bounds = event.currentTarget.getBoundingClientRect(); showMenu(node, bounds.left + 24, bounds.bottom); }
          }}>
          <span className="tree-chevron">{!node.file && (expanded ? <ChevronDownIcon/> : <ChevronRightIcon/>)}</span><FileIcon file={node.path} folder={!node.file}/><span className="change-name">{node.name}</span>
          {parent && <span className="change-parent">{parent}</span>}{node.file?.oldPath && <span className="change-parent">← {node.file.oldPath}</span>}{!node.file && <span className="change-count">{node.files.length} files</span>}
        </button>
        <button className="file-stage" disabled={props.busy || node.files.some(file => file.conflict)} title={props.staged ? 'Unstage · 取消暂存' : 'Stage · 暂存'} aria-label={`${props.staged ? '取消暂存' : '暂存'} ${node.path}`} onClick={() => props.onStage(node.files.map(file => file.path))}>{props.staged ? <MinusIcon/> : <PlusIcon/>}</button>
      </div>;
    })}
    {menu && <div className="branch-menu-dismiss" onClick={() => setMenu(undefined)} onContextMenu={event => { event.preventDefault(); setMenu(undefined); }} onKeyDown={event => { if (event.key === 'Escape') { event.preventDefault(); setMenu(undefined); } }}>
      <div className="branch-context-menu file-context-menu" role="menu" style={{ left: menu.x, top: menu.y }} onClick={event => event.stopPropagation()}>
        {menu.node.file && <button autoFocus role="menuitem" onClick={() => { props.onShowDiff(menu.node.path); setMenu(undefined); }}>Show Diff <kbd>Ctrl+D</kbd></button>}
        <button autoFocus={!menu.node.file} role="menuitem" disabled={props.busy || menu.node.files.some(file => file.conflict)} onClick={() => { props.onStage(menu.node.files.map(file => file.path)); setMenu(undefined); }}>{props.staged ? <MinusIcon/> : <PlusIcon/>}{props.staged ? 'Unstage' : 'Stage'}{!menu.node.file && ` (${menu.node.files.length} files)`}</button>
        {menu.node.file && props.onOpen && <button role="menuitem" onClick={() => { props.onOpen!(menu.node.path); setMenu(undefined); }}>Open File</button>}
        {props.onReveal && <button role="menuitem" onClick={() => { props.onReveal!(menu.node.path); setMenu(undefined); }}><FileIcon file={menu.node.path} folder/>在文件资源管理器中显示</button>}
      </div>
    </div>}
  </div>;
}
