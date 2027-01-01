import { Dialog as Base } from "radix-ui";
import { useRef, type ReactNode } from "react";

/** A `fixed` one is closed only by what is in it. */
type Props = { title: string; open: boolean; onClose: () => void; children: ReactNode; fixed?: boolean };

export const Dialog = ({ title, open, onClose, children, fixed }: Props) => {
  // Many things open the same one, so it remembers which it was.
  // Seen before it is drawn, as a field may take the focus at once.
  const opener = useRef<Element | null>(null),
    was = useRef(false);
  if (open && !was.current) opener.current = document.activeElement;
  was.current = open;
  // It says the same until it is gone.
  const last = useRef({ title, children });
  if (open) last.current = { title, children };
  return (
    <Base.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Base.Portal>
        <Base.Overlay className="shade fixed inset-0 z-20 bg-[#111]/35" />
        <Base.Content
          aria-describedby={undefined}
          // A second Enter isn't for it any more.
          inert={!open}
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            if (opener.current instanceof HTMLElement && opener.current.isConnected) opener.current.focus();
          }}
          className="window fixed top-1/2 left-1/2 z-30 max-h-[calc(100vh-48px)] w-[480px] -translate-x-1/2 -translate-y-1/2 scrolls rounded-box bg-white p-6 shadow-[0_12px_40px_rgb(17_17_17/0.22)] outline-none phone:top-auto phone:bottom-0 phone:left-0 phone:max-h-[94dvh] phone:w-full phone:translate-x-0 phone:translate-y-0 phone:rounded-b-none phone:p-5"
        >
          <div className="mb-4 flex items-center justify-between gap-4">
            <Base.Title className="head">{last.current.title}</Base.Title>
            {!fixed && (
              <Base.Close
                aria-label="Close"
                data-back=""
                className="group reach -mr-1 p-1 text-mid hover:text-ink phone:-my-3 phone:-mr-3.5 phone:p-[15px] phone:after:hidden"
              >
                <svg aria-hidden viewBox="0 0 14 14" className="moves size-3.5 group-hover:rotate-90 fill-none stroke-current stroke-[1.6]">
                  <path d="M1 1 13 13M13 1 1 13" />
                </svg>
              </Base.Close>
            )}
          </div>
          {last.current.children}
        </Base.Content>
      </Base.Portal>
    </Base.Root>
  );
};
