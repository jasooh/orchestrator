/** The same screens run on both. The window of the laptop app is never this narrow. */
export const phone = /Android/.test(navigator.userAgent) || matchMedia("(width < 640px)").matches;

/** What covers the whole window without being part of it, such as the camera. */
export const over: { leave: (() => void) | null } = { leave: null };

/** Presses what closes the topmost thing. `false` if there is nothing left to close. */
export const back = () => {
  if (over.leave) {
    over.leave();
    return true;
  }
  const all = (inside: string) => [...document.querySelectorAll<HTMLElement>(`${inside} [data-back]`)].at(-1);
  const dialog = document.querySelector("[role=dialog]");
  const close = dialog ? all("[role=dialog]") : (all("main") ?? all("nav"));
  close?.click();
  return !!dialog || !!close;
};

if (phone) {
  document.documentElement.classList.add("phone");
  // The keyboard makes the window smaller. What is being typed stays in sight.
  addEventListener("resize", () => {
    const at = document.activeElement;
    const line = at instanceof HTMLElement && at.isContentEditable ? getSelection()?.focusNode?.parentElement : at;
    if (line && line !== document.body) line.scrollIntoView({ block: "nearest" });
  });
  Object.assign(window, { back });
}
