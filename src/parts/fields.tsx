import type { ComponentProps, ReactNode } from "react";

export const Field = ({ label, children }: { label: string; children: ReactNode }) => (
  <label className="block min-w-0">
    <span className="mb-1 block text-[14px] text-mid">{label}</span>
    {children}
  </label>
);

const box =
  "h-10 phone:h-11 w-full min-w-0 rounded border border-edge bg-white px-3 hover:border-ink focus-visible:border-ink focus-visible:outline-offset-0";
export const Input = ({ className = "", ...rest }: ComponentProps<"input">) => <input className={`${box} ${className}`} {...rest} />;
export const Select = ({ className = "", ...rest }: ComponentProps<"select">) => (
  <select className={`wipe ${box} ${className}`} {...rest} />
);
