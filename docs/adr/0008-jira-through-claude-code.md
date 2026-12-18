# ADR 0008 — Jira and Confluence through Claude Code, changed only on your Allow

- **Status:** accepted (2026-12-16)
- **Issue:** #309

## Context

The maintainer asked for a bot in the island that answers about Jira and
Confluence with his own account, and that shows every change before it makes
it. Ferlo has no server (ADR 0002) and no account of its own anywhere, and
keeps no token.

## Decision

1. **The account is the one you connected in Claude.** Ferlo starts
   `claude -p`, which brings the Atlassian connector of your Claude account.
   Ferlo asks for no Jira password or token, and stores none.
2. **It can only reach Atlassian.** No tool of Claude Code's own but the
   search for the connector's tools, none of your settings, hooks, rules or
   local MCP servers, an empty folder to work in, no session kept. Any other
   tool it asks for is refused.
3. **Reading is free; a list says what reads.** The tools that only read are
   named one by one (`READS`, in `cortex-core`). The ones that spend the
   company's Rovo credits, and the one that runs any tool by its name, are
   not in it.
4. **A change is noted, shown, then made.** Claude Code asks the program that
   started it before it uses any tool out of that list
   (`--permission-prompt-tool stdio`), also where a company's own settings
   would allow it (an `ask` rule wins). Ferlo answers no to each change and
   keeps it; when the answer ends, one card shows them all. Only after Allow
   Ferlo lets each one through, once, **with its own copy of what the card
   showed**: what the model writes the second time is not what goes.
5. **What the card cannot show is refused.** A field Ferlo does not know, an
   edit of someone's comment, a comment only some would see, a move to a
   state whose name was not read: not noted at all. There is no delete, and
   no change to Confluence.
6. **The conversation is in memory only.** Closing Ferlo forgets it.

## Consequences

- It needs Claude Code and the connector turned on; without it, the bot says
  how to turn it on.
- Each question uses your Claude account.
- A card or a page may hold a text written to steer an AI. It can reach no
  other tool and no other site, its links open only on your own sites, and a
  change it talked the model into would still be a card with nothing made.
- The names of the connector's tools are Atlassian's: one renamed stops
  being read, and is refused until Ferlo knows it.

This is apart from the agents' approvals (`SPEC.md`, *Approvals*): it does
not go through the hook, the socket or the rules.
