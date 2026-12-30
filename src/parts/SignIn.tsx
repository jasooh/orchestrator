import type { Site } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { usePlanner } from "../state.tsx";

/** The way into a site. The check after it takes a while. */
export const SignIn = ({ site, className, solid }: { site: Site; className?: string; solid?: boolean }) => {
  const { signIn, signingIn, signedIn } = usePlanner();
  if (signedIn.includes(site)) return <span className="px-1 font-semibold">Signed in</span>;
  return (
    <Button size="small" variant={solid ? "solid" : "plain"} className={className} disabled={!!signingIn} onClick={() => void signIn(site)}>
      Sign in
    </Button>
  );
};
