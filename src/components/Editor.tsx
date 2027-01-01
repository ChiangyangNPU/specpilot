/**
 * 代码编辑器组件：基于 CodeMirror 6 封装，按语言加载高亮，受控同步外部内容并支持 Mod+S 保存。
 *
 * @author chiangyang
 */
import { useEffect, useRef } from "react";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { defaultHighlightStyle, syntaxHighlighting, StreamLanguage } from "@codemirror/language";
import { javascript } from "@codemirror/lang-javascript";
import { rust } from "@codemirror/lang-rust";
import { python } from "@codemirror/lang-python";
import { json } from "@codemirror/lang-json";
import { markdown } from "@codemirror/lang-markdown";
import { html } from "@codemirror/lang-html";
import { css } from "@codemirror/lang-css";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";
import { shell } from "@codemirror/legacy-modes/mode/shell";

/**
 * 按语言名返回对应的 CodeMirror 语言扩展；未识别的语言返回空扩展（不高亮）。
 *
 * @param language 语言名（如 typescript、rust、markdown、toml）
 * @returns CodeMirror 语言扩展
 *
 * @author chiangyang
 */
function languageExtension(language: string) {
  switch (language) {
    case "typescript":
      return javascript({ typescript: true });
    case "tsx":
      return javascript({ typescript: true, jsx: true });
    case "javascript":
      return javascript();
    case "jsx":
      return javascript({ jsx: true });
    case "rust":
      return rust();
    case "python":
      return python();
    case "json":
      return json();
    case "markdown":
      return markdown();
    case "html":
      return html();
    case "css":
      return css();
    case "toml":
      return StreamLanguage.define(toml);
    case "yaml":
      return StreamLanguage.define(yaml);
    case "shell":
      return StreamLanguage.define(shell);
    default:
      return [];
  }
}

/**
 * `Editor` 组件属性。
 *
 * @author chiangyang
 */
interface Props {
  content: string;
  language: string;
  readOnly: boolean;
  fontSize: number;
  /** 文档变化时回调，参数为全文。 */
  onChange: (content: string) => void;
  /** 用户按下 Mod+S 时回调。 */
  onSave: () => void;
}

/**
 * CodeMirror 6 编辑器（受控：外部内容变化时重建 state）。
 *
 * @author chiangyang
 */
export default function Editor({ content, language, readOnly, fontSize, onChange, onSave }: Props) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  // 回调经 ref 转发：每次渲染刷新 ref，使 EditorView 监听器总是调用最新回调而无需重建实例
  const onChangeRef = useRef(onChange);
  const onSaveRef = useRef(onSave);
  onChangeRef.current = onChange;
  onSaveRef.current = onSave;

  useEffect(() => {
    if (!hostRef.current) return;
    const state = EditorState.create({
      doc: content,
      extensions: [
        lineNumbers(),
        highlightActiveLine(),
        highlightActiveLineGutter(),
        history(),
        keymap.of([
          {
            // 拦截 Mod+S：阻止默认行为并调用 onSave（run 返回 true 表示已处理）
            key: "Mod-s",
            preventDefault: true,
            run: () => {
              onSaveRef.current();
              return true;
            },
          },
          ...defaultKeymap,
          ...historyKeymap,
          indentWithTab,
        ]),
        syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
        languageExtension(language),
        EditorView.lineWrapping,
        EditorView.editable.of(!readOnly),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            onChangeRef.current(update.state.doc.toString());
          }
        }),
        EditorView.theme({
          "&": { fontSize: `${fontSize}px`, height: "100%" },
          ".cm-scroller": { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace" },
        }),
      ],
    });
    const view = new EditorView({ state, parent: hostRef.current });
    viewRef.current = view;
    return () => {
      view.destroy();
      viewRef.current = null;
    };
    // 仅在文件身份 / 语言 / 只读变化时重建；内容变更由编辑器自身维护
  }, [language, readOnly, fontSize]);

  // 外部内容与编辑器不一致时重建（如切换 Tab 后组件未卸载的兜底）
  useEffect(() => {
    const view = viewRef.current;
    // 用整篇替换的 dispatch 而非重建实例，避免销毁重建带来的闪烁
    if (view && view.state.doc.toString() !== content) {
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: content },
      });
    }
  }, [content]);

  return <div ref={hostRef} className="editor-host" />;
}
