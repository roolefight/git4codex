import { useEffect, useState } from 'react';
import { ChevronDownIcon, Share2Icon } from '@radix-ui/react-icons';
import type { Commit, DiffResult, PushPreview, RepoState } from '../shared/protocol';
import type { GitTransport } from './host';
import { FileIcon } from './FileIcon';
import { DiffView } from './DiffView';

export function PushDialog({ state, call, onClose, onPushed }: { state: RepoState; call: GitTransport; onClose: () => void; onPushed: (state: RepoState) => void }) {
  const [plan, setPlan] = useState<PushPreview>();
  const [remote, setRemote] = useState('');
  const [branch, setBranch] = useState('');
  const [tracking, setTracking] = useState(false);
  const [commit, setCommit] = useState<Commit>();
  const [files, setFiles] = useState<string[]>([]);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [pushing, setPushing] = useState(false);
  const [file, setFile] = useState('');
  const [diff, setDiff] = useState<{ key: string; result?: DiffResult; error?: string }>();
  const diffKey = JSON.stringify([commit?.hash, file]);
  useEffect(() => {
    if (!file || !commit) return;
    let valid = true;
    call<DiffResult>({ action: 'diff', repo: state.repo, path: file, commit: commit.hash, staged: false }).then(result => { if (valid) setDiff({ key: diffKey, result }); }).catch(error => { if (valid) setDiff({ key: diffKey, error: String(error) }); });
    return () => { valid = false; };
  }, [call, state.repo, commit?.hash, file, diffKey]);
  useEffect(() => {
    let valid = true;
    call<PushPreview>({ action: 'pushPreview', repo: state.repo }).then(value => { if (valid) { setPlan(value); setRemote(value.remote); setBranch(value.branch); setTracking(value.setUpstream); setCommit(value.commits[0]); } }).catch(error => { if (valid) setError(String(error)); }).finally(() => { if (valid) setLoading(false); });
    return () => { valid = false; };
  }, [call, state.repo]);
  useEffect(() => {
    let valid = true; setFiles([]); setFile('');
    if (commit) void call<string[]>({ action: 'commitFiles', repo: state.repo, commit: commit.hash }).then(files => { if (valid) setFiles(files); }).catch(error => { if (valid) setError(String(error)); });
    return () => { valid = false; };
  }, [call, state.repo, commit]);
  const preview = async () => {
    setLoading(true); setError('');
    try { const next = await call<PushPreview>({ action: 'pushPreview', repo: state.repo, remote, branch }); setPlan(next); setCommit(next.commits[0]); }
    catch (error) { setPlan(undefined); setError(String(error)); }
    finally { setLoading(false); }
  };
  const push = async () => {
    if (!plan) return;
    setPushing(true); setError('');
    try { onPushed(await call<RepoState>({ action: 'push', repo: state.repo, version: plan.version, remote: plan.remote, branch: plan.branch, setUpstream: tracking })); onClose(); }
    catch (error) { setError(String(error)); setPlan(undefined); }
    finally { setPushing(false); }
  };
  const targetChanged = plan?.remote !== remote || plan?.branch !== branch;
  return <div className="push-modal" onKeyDown={event => {
    event.stopPropagation();
    if (event.key === 'Escape' && !pushing) onClose();
    if (event.key !== 'Tab') return;
    const controls = [...event.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),select:not(:disabled)')];
    const first = controls[0]; const last = controls.at(-1);
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
    if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
  }}>
    <section className="push-dialog" role="dialog" aria-modal="true" aria-label="Push Commits">
      <header><strong>Push Commits</strong><span>{state.name}</span></header>
      <div className="push-target"><Share2Icon/><strong>{plan?.source || state.branch}</strong><span>→</span><select aria-label="推送远端" value={remote} disabled={loading || pushing} onChange={event => setRemote(event.target.value)}>{(plan?.remotes ?? [remote]).filter(Boolean).map(name => <option key={name}>{name}</option>)}</select><span>/</span><input aria-label="目标分支" value={branch} disabled={loading || pushing} onChange={event => setBranch(event.target.value)} onKeyDown={event => { if (event.key === 'Enter') void preview(); }}/><button disabled={loading || pushing || !remote || !branch.trim()} onClick={() => void preview()}>刷新预览</button></div>
      {error && <div className="error-banner" role="alert">{error}</div>}
      <div className="push-review">
        <div className="push-commits"><div className="group-title"><ChevronDownIcon/>{state.name}<span>{loading ? '正在读取…' : `${plan?.count ?? 0} commits`}</span></div>{plan?.commits.map(item => <button className={`push-commit ${commit?.hash === item.hash ? 'selected' : ''}`} key={item.hash} onClick={() => setCommit(item)}><span>{item.subject}</span><small>{item.author}</small><code>{item.hash.slice(0, 7)}</code></button>)}{plan && !plan.count && <p className="group-empty">{plan.targetOid ? '没有待推送提交' : '将创建目标分支'}</p>}{plan && plan.count > plan.commits.length && <p className="group-empty">显示前 {plan.commits.length} 条；将推送全部 {plan.count} 条。</p>}</div>
        <div className="push-files"><div className="group-title">Changed Files</div>{files.map(file => <button key={file} className="file-row" disabled={!commit} onClick={() => setFile(file)} title="Show Diff"><FileIcon file={file}/><span>{file}</span></button>)}</div>
      </div>
      {file && <section className="push-diff"><div className="diff-toolbar"><span title={file}>{file}</span><button onClick={() => setFile('')}>返回推送列表</button></div>{diff?.key === diffKey && diff.error ? <div role="alert" className="error-banner">{diff.error}</div> : <DiffView file={file} diff={diff?.key === diffKey && diff.result ? { ...diff.result, canHunk: false } : undefined} loading={diff?.key !== diffKey} staged={false} commit={commit?.hash} busy={pushing} onHunk={() => {}}/>}</section>}
      <footer><label><input type="checkbox" checked={tracking} disabled={pushing} onChange={event => setTracking(event.target.checked)}/>设置上游分支</label><span className="push-head">{plan?.head.slice(0, 8)}</span><button autoFocus disabled={pushing} onClick={onClose}>Cancel</button><button className="primary" disabled={pushing || loading || !plan || targetChanged || !plan.count && !!plan.targetOid} onClick={() => void push()}>{pushing ? 'Pushing…' : 'Push'}</button></footer>
    </section>
  </div>;
}
