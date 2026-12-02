// What an Undo button says while an undo runs: how many songs a clean-up has put back so far, which can
// be the whole library; `plain` for anything else (it is over in a moment).
import { useCleanProgress } from "./cleanProgress";

export function UndoingLabel({ plain = "Undoing" }: { plain?: string }) {
  const { done, total } = useCleanProgress();
  return <>{total > 0 ? `Undoing ${done} of ${total}` : plain}</>;
}
