import { Checkbox as Base } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils.ts";
import { useTicked } from "../../motion.tsx";

/** The box is 18 px, and 40 px around it can be pressed. */
export const Checkbox = ({ className, ...rest }: ComponentProps<typeof Base.Root>) => (
  <Base.Root
    ref={useTicked(!!rest.checked)}
    data-flat=""
    className={cn(
      "group flex size-10 shrink-0 phone:size-11 items-center justify-center rounded focus-visible:-outline-offset-4",
      className,
    )}
    {...rest}
  >
    <span className="moves flex size-[18px] items-center justify-center rounded border-[1.5px] border-[#6b7079] bg-white group-hover:scale-115 group-hover:border-ink group-data-[state=checked]:border-ink group-data-[state=checked]:bg-ink">
      <Base.Indicator asChild>
        <svg aria-hidden viewBox="0 0 12 12" className="size-3 fill-none stroke-white stroke-2">
          <path pathLength="1" d="M2 6.5 4.7 9 10 3" />
        </svg>
      </Base.Indicator>
    </span>
  </Base.Root>
);
