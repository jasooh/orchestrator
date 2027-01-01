import { Slider as Base } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils.ts";

type Props = ComponentProps<typeof Base.Root> & {
  /** What each handle is, and how its value is said. */
  names: string[];
  say: (value: number) => string;
  /** Fills up to the handle, or between two. */
  filled?: boolean;
  /** Values with a tick on the line. */
  ticks?: number[];
};

export const Slider = ({ names, say, filled, ticks = [], className, ...rest }: Props) => {
  const { min = 0, max = 100, value = [] } = rest;
  return (
    <Base.Root className={cn("relative flex h-11 w-full touch-none items-center", className)} minStepsBetweenThumbs={1} {...rest}>
      <Base.Track className="relative h-1 w-full rounded-sm bg-rule">
        {filled && <Base.Range className="absolute h-full rounded-sm bg-ink" />}
      </Base.Track>
      {ticks.map((t) => (
        <i
          key={t}
          aria-hidden
          className="pointer-events-none absolute h-2 w-px bg-bar"
          style={{ left: `calc(8px + (100% - 16px) * ${(t - min) / (max - min)})` }}
        />
      ))}
      {value.map((v, i) => (
        <Base.Thumb
          key={i}
          aria-label={names[i] ?? names[0]}
          aria-valuetext={say(v)}
          className="moves block h-6 w-4 cursor-grab hover:scale-115 active:scale-105 rounded border-2 border-ink bg-white focus-visible:bg-ink active:cursor-grabbing"
        />
      ))}
    </Base.Root>
  );
};
