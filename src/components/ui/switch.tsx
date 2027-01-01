import { Switch as Base } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils.ts";

export const Switch = ({ className, ...rest }: ComponentProps<typeof Base.Root>) => (
  <Base.Root
    className={cn(
      "group relative h-[26px] w-11 shrink-0 rounded bg-[#7b818b] p-[3px] transition-colors duration-150 hover:bg-mid data-[state=checked]:bg-ink data-[state=checked]:hover:bg-[#444] phone:after:absolute phone:after:inset-x-0 phone:after:-inset-y-2.5",
      className,
    )}
    {...rest}
  >
    <Base.Thumb className="block size-5 rounded-[3px] bg-white transition-[translate,scale] duration-200 group-hover:scale-110 data-[state=checked]:translate-x-[18px]" />
  </Base.Root>
);
