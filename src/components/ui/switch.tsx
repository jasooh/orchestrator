import { Switch as Base } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils.ts";

export const Switch = ({ className, ...rest }: ComponentProps<typeof Base.Root>) => (
  <Base.Root
    className={cn(
      "h-[26px] w-11 shrink-0 rounded bg-[#7b818b] p-[3px] transition-colors duration-150 data-[state=checked]:bg-ink",
      className,
    )}
    {...rest}
  >
    <Base.Thumb className="block size-5 rounded-[3px] bg-white transition-transform duration-150 data-[state=checked]:translate-x-[18px]" />
  </Base.Root>
);
