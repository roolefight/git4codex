import Csharp from './icons/jetbrains/Csharp.svg';
import Csharp_dark from './icons/jetbrains/Csharp_dark.svg';
import archive from './icons/jetbrains/archive.svg';
import archive_dark from './icons/jetbrains/archive_dark.svg';
import c from './icons/jetbrains/c.svg';
import c_dark from './icons/jetbrains/c_dark.svg';
import config from './icons/jetbrains/config.svg';
import config_dark from './icons/jetbrains/config_dark.svg';
import cpp from './icons/jetbrains/cpp.svg';
import cpp_dark from './icons/jetbrains/cpp_dark.svg';
import css from './icons/jetbrains/css.svg';
import css_dark from './icons/jetbrains/css_dark.svg';
import docker from './icons/jetbrains/docker.svg';
import docker_dark from './icons/jetbrains/docker_dark.svg';
import folder from './icons/jetbrains/folder.svg';
import folder_dark from './icons/jetbrains/folder_dark.svg';
import go from './icons/jetbrains/go.svg';
import go_dark from './icons/jetbrains/go_dark.svg';
import graphql from './icons/jetbrains/graphql.svg';
import graphql_dark from './icons/jetbrains/graphql_dark.svg';
import html from './icons/jetbrains/html.svg';
import html_dark from './icons/jetbrains/html_dark.svg';
import image from './icons/jetbrains/image.svg';
import image_dark from './icons/jetbrains/image_dark.svg';
import java from './icons/jetbrains/java.svg';
import javaScript from './icons/jetbrains/javaScript.svg';
import javaScript_dark from './icons/jetbrains/javaScript_dark.svg';
import java_dark from './icons/jetbrains/java_dark.svg';
import json from './icons/jetbrains/json.svg';
import json_dark from './icons/jetbrains/json_dark.svg';
import kotlin from './icons/jetbrains/kotlin.svg';
import kotlin_dark from './icons/jetbrains/kotlin_dark.svg';
import markdown from './icons/jetbrains/markdown.svg';
import markdown_dark from './icons/jetbrains/markdown_dark.svg';
import properties from './icons/jetbrains/properties.svg';
import properties_dark from './icons/jetbrains/properties_dark.svg';
import python from './icons/jetbrains/python.svg';
import python_dark from './icons/jetbrains/python_dark.svg';
import rust from './icons/jetbrains/rust.svg';
import rust_dark from './icons/jetbrains/rust_dark.svg';
import shell from './icons/jetbrains/shell.svg';
import shell_dark from './icons/jetbrains/shell_dark.svg';
import sql from './icons/jetbrains/sql.svg';
import sql_dark from './icons/jetbrains/sql_dark.svg';
import text from './icons/jetbrains/text.svg';
import text_dark from './icons/jetbrains/text_dark.svg';
import toml from './icons/jetbrains/toml.svg';
import toml_dark from './icons/jetbrains/toml_dark.svg';
import unknown from './icons/jetbrains/unknown.svg';
import unknown_dark from './icons/jetbrains/unknown_dark.svg';
import xml from './icons/jetbrains/xml.svg';
import xml_dark from './icons/jetbrains/xml_dark.svg';
import yaml from './icons/jetbrains/yaml.svg';
import yaml_dark from './icons/jetbrains/yaml_dark.svg';

const icons = {
  Csharp: [Csharp, Csharp_dark],
  archive: [archive, archive_dark],
  c: [c, c_dark],
  config: [config, config_dark],
  cpp: [cpp, cpp_dark],
  css: [css, css_dark],
  docker: [docker, docker_dark],
  folder: [folder, folder_dark],
  go: [go, go_dark],
  graphql: [graphql, graphql_dark],
  html: [html, html_dark],
  image: [image, image_dark],
  java: [java, java_dark],
  javaScript: [javaScript, javaScript_dark],
  json: [json, json_dark],
  kotlin: [kotlin, kotlin_dark],
  markdown: [markdown, markdown_dark],
  properties: [properties, properties_dark],
  python: [python, python_dark],
  rust: [rust, rust_dark],
  shell: [shell, shell_dark],
  sql: [sql, sql_dark],
  text: [text, text_dark],
  toml: [toml, toml_dark],
  unknown: [unknown, unknown_dark],
  xml: [xml, xml_dark],
  yaml: [yaml, yaml_dark],
};
const extensions: Record<string, keyof typeof icons> = {
  js:'javaScript', jsx:'javaScript', mjs:'javaScript', cjs:'javaScript',
  java:'java', class:'java', kt:'kotlin', kts:'kotlin', py:'python', pyw:'python', go:'go', rs:'rust',
  json:'json', jsonc:'json', css:'css', scss:'css', less:'css', html:'html', htm:'html', vue:'html', svelte:'html',
  xml:'xml', svg:'image', yaml:'yaml', yml:'yaml', toml:'toml', md:'markdown', markdown:'markdown',
  txt:'text', log:'text', ini:'config', conf:'config', properties:'properties', sh:'shell', bash:'shell', zsh:'shell', ps1:'shell',
  sql:'sql', graphql:'graphql', gql:'graphql', c:'c', h:'c', cpp:'cpp', hpp:'cpp', cs:'Csharp',
  png:'image', jpg:'image', jpeg:'image', gif:'image', webp:'image', ico:'image', zip:'archive', gz:'archive', tar:'archive', jar:'archive',
};
export function FileIcon({ file, folder = false }: { file: string; folder?: boolean }) {
  const name = file.split('/').at(-1)!.toLowerCase();
  const extension = name.split('.').at(-1)!;
  const kind = folder ? 'folder' : name === 'dockerfile' || name.startsWith('dockerfile.') ? 'docker' : name.startsWith('.env') || name === '.gitignore' ? 'config' : extensions[extension] ?? 'unknown';
  const [light, dark] = icons[kind];
  // Community has no bundled TypeScript file icon; preserve the actual asset and label the extension.
  const label = ['ts','tsx','mts','cts'].includes(extension) ? extension.toUpperCase() : undefined;
  return <span className="file-type-icon" title={folder ? '目录' : label || extension} aria-hidden="true"><img className="icon-light" src={light} alt=""/><img className="icon-dark" src={dark} alt=""/>{label && <small>{label}</small>}</span>;
}
