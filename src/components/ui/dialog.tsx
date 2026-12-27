import { Dialog as Base } from "radix-ui";
import type { ReactNode } from "react";

type Props = { title: string; open: boolean; onClose: () => void; children: ReactNode };

export const Dialog = ({ title, open, onClose, children }: Props) => (
  <Base.Root open={open} onOpenChange={(o) => !o && onClose()}>
    <Base.Portal>
      <Base.Overlay className="fixed inset-0 z-20 bg-[#111]/35" />
      <Base.Content
        aria-describedby={undefined}
        className="fixed top-1/2 left-1/2 z-30 max-h-[calc(100vh-48px)] w-[480px] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-box bg-white p-6 shadow-[0_12px_40px_rgb(17_17_17/0.22)] outline-none"
      >
        <div className="mb-4 flex items-center justify-between gap-4">
          <Base.Title className="head">{title}</Base.Title>
          <Base.Close aria-label="Close" className="reach -mr-1 p-1 text-mid hover:text-ink">
            <svg aria-hidden viewBox="0 0 14 14" className="size-3.5 fill-none stroke-current stroke-[1.6]">
              <path d="M1 1 13 13M13 1 1 13" />
            </svg>
          </Base.Close>
        </div>
        {children}
      </Base.Content>
    </Base.Portal>
  </Base.Root>
);
