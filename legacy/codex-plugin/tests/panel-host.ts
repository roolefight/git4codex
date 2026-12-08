// Development test host only. The shipped plugin embeds panel.html via MCP.
import type { McpUiStyles } from '@modelcontextprotocol/ext-apps';
import { AppBridge, PostMessageTransport } from '@modelcontextprotocol/ext-apps/app-bridge';
import { z } from 'zod';

const frame = document.querySelector<HTMLIFrameElement>('iframe')!;
const status = document.getElementById('host-status')!;
const bridge = new AppBridge(null, { name: 'Git Workbench protocol test host', version: '1' }, { serverTools: {}, experimental: { 'openai/files': {} } }, {
  hostContext: { theme: 'dark', styles: { variables: { '--color-background-primary': '#181818', '--color-background-tertiary': '#2b2b2b', '--color-text-primary': '#ededed', '--color-border-primary': '#303030' } as McpUiStyles }, displayMode: 'fullscreen', availableDisplayModes: ['inline', 'fullscreen'], platform: 'desktop' },
});
const views: AppBridge[] = [bridge];
let review: AppBridge | undefined;
bridge.setRequestHandler(z.object({ method: z.literal('openai/files/open'), params: z.object({ path: z.string() }) }), async request => {
  const response = await fetch('/review', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(request.params) });
  if (!response.ok) throw new Error(await response.text());
  const document = await response.text();
  const uri = 'host-resource://review-document';
  if (review) { await review.close(); views.splice(1); }
  const viewer = documentElement();
  review = new AppBridge(null, { name: 'File viewer protocol test host', version: '1' }, { serverResources: {}, experimental: { 'openai/resource': {} } }, { hostContext: { theme: 'dark', displayMode: 'fullscreen' } });
  views.push(review);
  review.onreadresource = async params => { if (params.uri !== uri) throw new Error('Unknown resource'); return { contents: [{ uri, mimeType: 'application/json', text: document }] }; };
  const current = review;
  current.oninitialized = async () => { await current.sendToolInput({ arguments: { file: { name: 'review.git4codex-diff', resourceUri: uri } } }); };
  await current.connect(new PostMessageTransport(viewer.contentWindow!, viewer.contentWindow!));
  viewer.src = '/diff-panel';
  return {};
});
function documentElement() {
  document.getElementById('diff-frame')?.remove();
  const viewer = document.createElement('iframe');
  viewer.id = 'diff-frame'; viewer.title = 'Independent Git Diff'; viewer.setAttribute('sandbox', 'allow-scripts');
  document.getElementById('panels')!.append(viewer); frame.style.flex = '0 0 380px';
  return viewer;
}
bridge.oncalltool = async params => {
  const response = await fetch('/tool', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(params) });
  if (!response.ok) throw new Error(await response.text());
  return response.json();
};
bridge.oninitialized = async () => {
  status.textContent = 'SDK bridge connected · test repository only';
  await bridge.sendToolInput({ arguments: {} });
  await bridge.sendToolResult(await (await fetch('/initial')).json());
};
document.getElementById('light')!.onclick = () => views.forEach(view => view.setHostContext({ theme: 'light', styles: { variables: { '--color-background-primary': '#ffffff', '--color-background-tertiary': '#f0f0f0', '--color-text-primary': '#080808', '--color-border-primary': '#e4e4e4' } as McpUiStyles } }));
document.getElementById('dark')!.onclick = () => views.forEach(view => view.setHostContext({ theme: 'dark', styles: { variables: { '--color-background-primary': '#181818', '--color-background-tertiary': '#2b2b2b', '--color-text-primary': '#ededed', '--color-border-primary': '#303030' } as McpUiStyles } }));
document.getElementById('narrow')!.onclick = () => { frame.style.width = '440px'; frame.style.flex = '0 0 440px'; };
document.getElementById('wide')!.onclick = () => { frame.style.width = '100%'; frame.style.flex = '1 1 0'; };
await bridge.connect(new PostMessageTransport(frame.contentWindow!, frame.contentWindow!));
frame.src = '/panel';
