# ADR 0009 — What comes next, through Spotify's site and an app of your own

- **Status:** accepted (2026-12-17)
- **Issue:** #315

## Context

The Spotify app on the Mac tells which song plays, and takes commands; it does
not tell which other songs the playlist has, nor what comes next. Only Spotify's site does, to an
app registered there and for an account that signed in. Ferlo has no server
(ADR 0002), and until now kept no key of anyone's.

## Decision

1. **The app at the site is yours.** Each person registers one, free, and
   pastes its Client ID, which is not a secret. One of ours would serve five
   people at most, and its limits would be everybody's. Spotify asks for
   Premium of who registers it.
2. **You sign in on Spotify's page, in your browser** (Authorization Code with
   PKCE). Ferlo sees no password and asks for no Client Secret. The answer
   comes back to `127.0.0.1`, where Ferlo listens only while it waits, five
   minutes at most, and takes only the answer to what it asked (`state`).
3. **It can only read:** what plays and what comes next, your playlists, the
   songs you liked (`user-read-currently-playing`, `user-read-playback-state`,
   `playlist-read-private`, `playlist-read-collaborative`,
   `user-library-read`). Playing a song, or going on to one, is still asked of
   the Spotify app, as every other control.
4. **The key is in the Mac's Keychain**, put there by the system's `security`,
   as `gh` does with its own; it goes in by its input, never in a command,
   where other programs could see it. What lasts an hour is only in memory.
   No page of Ferlo's ever gets either.
5. **Spotify's site is asked through the system's `curl`**, as the photos are:
   no new dependency. The key goes in by its input too.

## Consequences

- Any program running as you can ask the Keychain for it, as it can for
  `gh`'s: Ferlo is not signed by Apple, so the Keychain cannot tell it from
  another. What it opens is the reading of those things.
- Every six months Spotify asks you to sign in again.
- Playlists made by Spotify do not tell their songs, to anyone: for them, only
  the next twenty show.
- The site cannot be asked to go on to a song further ahead: Ferlo asks the
  Spotify app for the next one so many times.
- macOS only, as Music.
