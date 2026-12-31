import { useEffect, useRef, useState } from "react";

// Where to go on typing after a new line is saved.
let goOn: string | null = null;

export const written = (before: string, now: string) => `${now || before} ${!before ? "added" : now ? "saved" : "deleted"}`;

type Props = {
  text: string;
  name: string;
  empty: string;
  /** Stands in the empty line instead of its name. */
  example?: string;
  save: (text: string) => Promise<unknown>;
  className?: string;
};

/** One line of a list that is typed. The last one has no text yet. */
export const Typed = ({ text, name, empty, example = empty, save, className = "h-full" }: Props) => {
  const [value, setValue] = useState(text);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => setValue(text), [text]);
  useEffect(() => {
    if (text || goOn !== empty) return;
    goOn = null;
    field.current?.focus();
  }, []);
  const done = () => {
    const now = value.trim();
    if (now === text) setValue(text);
    else void save(now);
  };
  return (
    <input
      ref={field}
      value={value}
      placeholder={example}
      aria-label={text ? `${name}: ${text}` : empty}
      maxLength={200}
      spellCheck={false}
      onChange={(e) => setValue(e.target.value)}
      onBlur={done}
      onKeyDown={(e) => {
        if (e.key === "Escape") setValue(text);
        if (e.key === "Enter") {
          goOn = !text && value.trim() ? empty : null;
          e.currentTarget.blur();
        }
      }}
      className={`w-full min-w-0 flex-1 bg-transparent font-semibold focus-visible:outline-0 ${className}`}
    />
  );
};
