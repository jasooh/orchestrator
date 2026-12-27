import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { useEffect, useRef, useState } from "react";
import { api, why } from "../api.ts";
import { usePlanner } from "../state.tsx";

const WAIT = 800;
// Bold, italic and lists. Whatever else is pasted keeps only its words.
const kit = StarterKit.configure({
  blockquote: false,
  code: false,
  codeBlock: false,
  dropcursor: false,
  gapcursor: false,
  heading: false,
  horizontalRule: false,
  link: false,
  orderedList: false,
  strike: false,
  trailingNode: false,
  underline: false,
});

/** Saved on its own a moment after typing, and at once when it is left. */
export const Notes = () => {
  const { say } = usePlanner();
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    let here = true;
    api.note().then(
      (t) => here && setText(t),
      (e) => say({ text: why(e), bad: true }),
    );
    return () => void (here = false);
  }, []);
  return text === null ? <div className="h-[449px] shrink-0 rounded-box border border-line" /> : <Editor text={text} />;
};

const Editor = ({ text }: { text: string }) => {
  const { say } = usePlanner();
  const wait = useRef<ReturnType<typeof setTimeout>>(undefined);
  const unsaved = useRef<string | null>(null);
  const save = () => {
    clearTimeout(wait.current);
    const now = unsaved.current;
    if (now === null) return;
    unsaved.current = null;
    api.setNote(now).catch((e) => {
      unsaved.current ??= now;
      say({ text: why(e), bad: true });
    });
  };
  const editor = useEditor({
    extensions: [kit],
    content: text,
    injectCSS: false,
    editorProps: { attributes: { class: "notes", role: "textbox", "aria-multiline": "true", "aria-label": "Notes", spellcheck: "false" } },
    onUpdate: ({ editor }) => {
      unsaved.current = editor.isEmpty ? "" : editor.getHTML();
      clearTimeout(wait.current);
      wait.current = setTimeout(save, WAIT);
    },
    onBlur: save,
  });
  useEffect(() => {
    document.addEventListener("visibilitychange", save);
    return () => {
      document.removeEventListener("visibilitychange", save);
      save();
    };
  }, []);
  const on = useEditorState({
    editor,
    selector: ({ editor: e }) => {
      const on = (name: string) => e.isFocused && e.isActive(name);
      return { bold: on("bold"), italic: on("italic"), list: on("bulletList") };
    },
  });
  const tool = (name: string, pressed: boolean, run: () => void, inside: React.ReactNode) => (
    <button
      type="button"
      aria-label={name}
      aria-pressed={pressed}
      onMouseDown={(e) => e.preventDefault()}
      onClick={run}
      className={`flex h-9 w-10 items-center justify-center rounded font-bold ${pressed ? "bg-ink text-white" : "hover:bg-row"}`}
    >
      {inside}
    </button>
  );
  return (
    <section aria-label="Notes" className="shrink-0 rounded-box border border-line">
      <div className="flex h-12 items-center justify-between border-b border-line pr-2 pl-4">
        <h2 className="head">Notes</h2>
        <div className="flex gap-0.5">
          {tool("Bold", on.bold, () => editor.chain().focus().toggleBold().run(), "B")}
          {tool("Italic", on.italic, () => editor.chain().focus().toggleItalic().run(), <i>I</i>)}
          {tool(
            "List",
            on.list,
            () => editor.chain().focus().toggleBulletList().run(),
            <svg aria-hidden viewBox="0 0 24 24" className="size-5 fill-none stroke-current stroke-2" strokeLinecap="round">
              <path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01" />
            </svg>,
          )}
        </div>
      </div>
      <EditorContent editor={editor} className="h-[400px] scrolls [&>div]:h-auto [&>div]:min-h-full" />
    </section>
  );
};
