import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { App, applyDocumentTheme, applyHostStyleVariables, type McpUiHostContext } from '@modelcontextprotocol/ext-apps';
import { OpenAIExtensions } from '@openai/mcp-extensions/app';
import { DiffView } from '../ui/DiffView';
import { FileIcon } from '../ui/FileIcon';
import { diffDocumentSchema, type DiffDocument } from './diff-document';

const bridge = new App({ name: 'Git Diff', version: '0.7.2' }, {}, { autoResize: false });
const extensions = new OpenAIExtensions(bridge);
function DiffPanel() {
  const [document, setDocument] = useState<DiffDocument>();
  const [error, setError] = useState('');
  useEffect(() => {
    let uri = '';
    let generation = 0;
    const theme = (context: McpUiHostContext) => { if (context.theme) applyDocumentTheme(context.theme); if (context.styles?.variables) applyHostStyleVariables(context.styles.variables); };
    const read = async () => {
      const current = ++generation;
      try {
        if (!extensions.resources) throw new Error('当前宿主未提供独立文件视图，请使用 Commit 面板的 Diff 预览。');
        const response = await extensions.resources.read({ uri, representation: 'text' });
        const content = response.contents.find(item => item.uri === uri) ?? response.contents[0];
        if (!content || !('text' in content)) throw new Error('无法读取 Diff 文档。');
        const next = diffDocumentSchema.parse(JSON.parse(content.text));
        if (generation === current) { setDocument(next); setError(''); }
      } catch (error) { if (generation === current) setError(String(error)); }
    };
    bridge.ontoolinput = input => {
      const file = input.arguments?.file as { resourceUri?: string } | undefined;
      if (!file?.resourceUri) return;
      const previous = uri; uri = file.resourceUri; setDocument(undefined);
      if (previous) void extensions.resources?.unsubscribe({ uri: previous }).catch(() => {});
      void read(); void extensions.resources?.subscribe({ uri }).catch(() => {});
    };
    let removeHandler = () => {};
    bridge.onhostcontextchanged = theme;
    void bridge.connect().then(() => {
      theme(bridge.getHostContext() ?? {});
      removeHandler = extensions.resources?.addUpdateHandler(notification => { if (notification.params.uri === uri) void read(); }) ?? (() => {});
    }).catch(error => setError(String(error)));
    return () => { generation++; removeHandler(); void bridge.close(); };
  }, []);
  return <main className="standalone-diff">
    {error && <div className="error-banner" role="alert">{error}</div>}
    {document && <div className="diff-toolbar"><div className="flex items-center gap-2"><FileIcon file={document.file}/><strong>{document.file}</strong></div><span>{document.repository}</span></div>}
    <DiffView file={document?.file ?? ''} diff={document?.diff} staged={document?.staged ?? false} commit={document?.commit} loading={!document && !error} busy={false} onHunk={() => {}}/>
    {document && <footer className="status-bar">只读 Diff · {new Date(document.createdAt).toLocaleString()} · 在 Commit 面板重新打开以更新</footer>}
  </main>;
}
createRoot(document.getElementById('root')!).render(<DiffPanel/>);
