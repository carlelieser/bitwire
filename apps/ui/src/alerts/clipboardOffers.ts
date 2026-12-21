// How a copied link is offered (FEATURES F-1.2): a toast with **Download**
// while the window is in front, an OS notification otherwise.

import type { CopiedLink } from "../clipboard/links";
import { toasts, type ToastQueue } from "../components/toasts";
import type { Notifier } from "../notify/notifier";
import { copiedLinks, copiedLinksToast } from "../notify/wording";

export interface OfferDeps {
  notifier: Pick<Notifier, "post">;
  isAttended: () => boolean;
  /** Adds the links as a paste would: the add dialog, or quick add. */
  add: (text: string) => void;
  /** Brings the main window forward. */
  showWindow: () => Promise<void>;
  toasts?: ToastQueue;
}

export function presentOffer(deps: OfferDeps): (links: CopiedLink[]) => void {
  const queue = deps.toasts ?? toasts;
  const textOf = (links: CopiedLink[]) => links.map((link) => link.url).join("\n");
  return (links) => {
    if (deps.isAttended()) {
      queue.show({ message: copiedLinksToast(links), action: { label: "Download", onClick: () => deps.add(textOf(links)) } });
      return;
    }
    void deps.notifier.post("clipboard", copiedLinks(links), () => void deps.showWindow().then(() => deps.add(textOf(links))));
  };
}
