type Props<T extends string> = { name: string; value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void };

export const Segments = <T extends string>({ name, value, options, onChange }: Props<T>) => (
  <div
    role="group"
    aria-label={name}
    className="inline-flex h-10 shrink-0 gap-0.5 rounded-[5px] bg-panel p-[3px] phone:h-11 phone:max-w-full"
  >
    {options.map(([v, text]) => (
      <button
        key={v}
        type="button"
        aria-pressed={v === value}
        onClick={() => v !== value && onChange(v)}
        className={`rounded px-3 font-semibold phone:relative phone:min-w-11 phone:flex-auto phone:px-1.5 phone:after:absolute phone:after:inset-x-0 phone:after:-inset-y-1 ${v === value ? "bg-white" : "text-mid hover:text-ink"}`}
      >
        {text}
      </button>
    ))}
  </div>
);
