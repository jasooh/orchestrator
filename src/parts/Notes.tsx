import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { useEffect, useRef, useState } from "react";
import { api, why } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { since } from "../dates.ts";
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

const LOST = "Couldn't be saved";

/** Saved on its own a moment after typing, and at once when it is left. */
export const Notes = () => {
  const { say, saved } = usePlanner();
  const [text, setText] = useState<string | null>(null);
  // Again when another device sent something.
  useEffect(() => {
    let here = true;
    api.note().then(
      (t) => here && setText(t),
      (e) => say({ text: why(e), bad: true }),
    );
    return () => void (here = false);
  }, [saved]);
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
    api.setNote(now).catch(() => {
      unsaved.current ??= now;
      say({ text: LOST, bad: true });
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
  // What another device wrote, unless something is being typed here. Then the
  // other one becomes the older version.
  useEffect(() => {
    if (unsaved.current === null && (editor.isEmpty ? "" : editor.getHTML()) !== text) put(text);
  }, [text]);
  useEffect(() => {
    document.addEventListener("visibilitychange", save);
    return () => {
      document.removeEventListener("visibilitychange", save);
      save();
    };
  }, []);
  const put = (now: string) => editor.commands.setContent(now, { emitUpdate: false });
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
      className={`flex h-9 w-10 items-center justify-center rounded font-bold phone:h-11 ${pressed ? "bg-ink text-white" : "hover:bg-row"}`}
    >
      {inside}
    </button>
  );
  return (
    <section aria-label="Notes" className="shrink-0 rounded-box border border-line">
      <div className="flex h-12 items-center justify-between border-b border-line pr-2 pl-4">
        <h2 className="head">Notes</h2>
        <div className="flex items-center gap-0.5">
          <Older
            put={(old) => {
              put(old);
              void api.setNote(old).catch(() => say({ text: LOST, bad: true }));
            }}
          />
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
      <EditorContent
        editor={editor}
        className="h-[400px] scrolls phone:h-[260px] phone:short:h-[200px] [&>div]:h-auto [&>div]:min-h-full"
      />
    </section>
  );
};

/** What the page said before, for when two devices wrote it at once. */
const Older = ({ put }: { put: (text: string) => void }) => {
  const { now } = usePlanner();
  const [all, setAll] = useState<{ at: string; text: string }[] | null>(null);
  // Only the words: this is not the editor, which decides what it takes in.
  const words = (html: string) => new DOMParser().parseFromString(html.replaceAll("</p>", "\n</p>"), "text/html").body.textContent?.trim();
  return (
    <>
      <button type="button" className="link reach mr-3 text-[14px]" onClick={() => void api.oldNotes().then(setAll)}>
        Older
      </button>
      <Dialog title="Older notes" open={all !== null} onClose={() => setAll(null)}>
        {!all?.length && <p className="text-mid">None</p>}
        {all?.map((v) => (
          <div key={v.at} className="flex items-start gap-4 border-t border-line py-3">
            <div className="min-w-0 flex-1">
              <span className="block text-[14px] text-mid">{since(v.at, now.day)}</span>
              <p className="words line-clamp-6 whitespace-pre-line">{words(v.text)}</p>
            </div>
            <Button
              size="small"
              onClick={() => {
                put(v.text);
                setAll(null);
              }}
            >
              Restore
            </Button>
          </div>
        ))}
      </Dialog>
    </>
  );
};
