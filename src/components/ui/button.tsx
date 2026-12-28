import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils.ts";

const look = cva(
  "inline-flex shrink-0 items-center justify-center rounded border font-semibold whitespace-nowrap transition-colors duration-100 disabled:cursor-default",
  {
    variants: {
      variant: {
        plain: "border-edge bg-white hover:border-ink disabled:text-quiet disabled:hover:border-edge",
        solid: "border-ink bg-ink text-white hover:bg-[#333] disabled:border-line disabled:bg-line disabled:text-quiet",
        alert: "border-alert bg-alert text-white hover:bg-[#8d0a1e]",
      },
      size: { normal: "h-10 px-3.5 phone:h-11", small: "h-9 px-3.5 phone:h-11", icon: "h-7 w-8 border-edge phone:size-11" },
    },
    defaultVariants: { variant: "plain", size: "normal" },
  },
);

export const Button = ({ className, variant, size, ...rest }: ComponentProps<"button"> & VariantProps<typeof look>) => (
  <button type="button" className={cn(look({ variant, size }), className)} {...rest} />
);
