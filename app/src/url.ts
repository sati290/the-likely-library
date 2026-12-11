// The URL's contract: `#e=<edition>&a=<address>`, in the fragment so addresses never reach the
// server, and no page, so a link opens page 1 (docs/decisions/0058-url-fragment-edition-address.md).

/** What a URL's fragment says: an edition and an address, either maybe missing. */
export type Link = { edition?: string; address?: string };

/** The fragment of `hash` (`location.hash`, with or without its `#`) read as a link. */
export function parse(hash: string): Link {
  const query = new URLSearchParams(hash.replace(/^#/, ""));
  const edition = query.get("e") || undefined;
  const address = query.get("a") || undefined;
  return { ...(edition && { edition }), ...(address && { address }) };
}

/** The fragment, with its `#`, of the link to `address` in `edition`. */
export const format = (edition: string, address: string): string => `#e=${encodeURIComponent(edition)}&a=${encodeURIComponent(address)}`;

/** What to do with `link` on a site serving `edition`: open its address, go home (no address), or
 * go home told why it can't be opened here. */
export function route(link: Link, edition: string): { open: string } | { home: true; notice?: string } {
  if (!link.address) return { home: true };
  if (link.edition === edition) return { open: link.address };
  return {
    home: true,
    notice: link.edition
      ? `That link is for edition ${link.edition}; this site serves ${edition}, where its address opens another document.`
      : `That link names no edition; this site serves ${edition}.`,
  };
}
