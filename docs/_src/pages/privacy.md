---
title: Privacy
description: Hydra collects no data. What the hydra command, and the earlier desktop app and browser extensions, do with your data.
---
# Privacy

Last updated: 29 December 2026

**Hydra does not collect, sell or share any of your data.** It contains no analytics, telemetry, crash reports or advertising. There is no account, and no server of ours that it talks to.

## The hydra command and libhydra

They connect only to the addresses you give them, to the servers those redirect to or name as mirrors, and to a proxy if you set one. Nothing is requested in the background and there is no update check.

Files stay on your computer: your downloads, a `.hydra` file beside an unfinished one, the queue of `hydra interactive`, and cookie or log files if you ask for them. `--cookies-from-browser` reads the cookies of the browser you name, and sends only the ones that belong to the site you are downloading from.

## This website

The pages set no cookies. The only thing they load from another site is the number of stars beside the GitHub link: your browser asks GitHub for it, at most once an hour while the tab is open, and GitHub sees your IP address as with any visit. If you choose the dark or light theme, your browser remembers it; the choice is not sent anywhere. The site is hosted on GitHub Pages, which may log visits as described in [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## The desktop app and browser extensions

These belong to Hydra 1.x and are not part of later versions. This section applies to copies that are still installed.

Neither the app nor the extensions collect any data. The extension passes downloads to the Hydra app on the same computer, over `127.0.0.1` or through a local helper program. Nothing it reads is sent anywhere else.

| Data | Why it is read | Where it goes |
|---|---|---|
| Address, name, type and size of a download | To decide whether to pass it to Hydra | The local app |
| Cookies for the address being downloaded | So that downloads behind a login work | The local app, for that download |
| Links on the page, or the selected ones | For the "Download with Hydra" and "Download all links" menu items | The local app, when you use them |
| Type and length headers of requests on the page | To list playable media in the popup | The browser's session storage, and the local app if you click Download |
| Extension settings | To remember your choices | Stored in your browser |

The extension asks for the `downloads`, `cookies`, `contextMenus`, `storage`, `tabs`, `nativeMessaging` and `webRequest` permissions and access to all sites. They are used only for the hand-over described above, never to follow your browsing, build a profile or show advertising. The extension runs no code from outside its own package.

The desktop app may ask GitHub for new releases, and this website for its plugin list.

## Children

Hydra is a general tool that is not directed at children. It collects no data from anyone.

## Changes and contact

A new version of this policy is posted at this address, with a new date. Ask questions in the [issue tracker](https://github.com/Sensifai-BV/hydra/issues), and report security problems through [GitHub security advisories](https://github.com/Sensifai-BV/hydra/security/advisories/new).
