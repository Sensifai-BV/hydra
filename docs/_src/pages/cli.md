---
title: CLI guide
description: How to use the hydra command: saving files, parallel downloads, mirrors, resuming, checksums, scripting, and moving from curl or wget.
---
# CLI guide

The first part of this guide covers what people do most. After that comes [every option](#every-option), with an explanation and an example.

## The basics

Without other options the response goes to the terminal:

```bash
hydra https://example.com/
```

Save it under the name in the URL with `-O`, or under a name of your own with `-o`. Add `-L` to follow redirects, which most download links need:

```bash
hydra -LO https://example.com/archive.tar.gz
```

```bash
hydra -L -o latest.tar.gz https://example.com/archive.tar.gz
```

`-s` is silent, `-S` still shows errors, and `-f` treats an HTTP error as a failure. Together they suit scripts:

```bash
hydra -sSfL -o data.json https://example.com/data.json
```

## Parallel downloads

You do not have to ask for one. Hydra opens more connections when all of these are true:

- the request is a plain GET and the result is saved to a file
- the file is 1 MiB or larger
- the server says that it supports ranges

If the server refuses the extra requests, the first response is read to its end. To set the number of connections yourself:

```bash
hydra --connections 8 -LO https://example.com/big.iso
```

`--connections 1` turns parallel downloading off. `--polite` uses one connection for each host, for small servers. `--limit-rate 5M` caps the total speed.

## Download and run a script

Many programs are installed with a script. Save it first, read it, then run it:

```bash
hydra -fsSL https://get.docker.com -o install-docker.sh
less install-docker.sh
sh install-docker.sh
```

Or hand it straight to the shell:

```bash
hydra -fsSL https://get.docker.com | sh
```

`-f` stops at an error page instead of saving it, `-s` hides the progress, `-S` still shows errors, and `-L` follows redirects. The script runs with your rights, so use only addresses you trust.

## Several mirrors

Several URLs normally mean several files. With `--mirrors` they are copies of one file, and Hydra takes ranges from all of them:

```bash
hydra --mirrors -o big.iso https://a.example/big.iso https://b.example/big.iso
```

Mirrors have to agree on the size and on a strong `ETag`. Independent mirrors often have different tags. A [Metalink](manual.html#METALINK) document solves that, because it states the size and the digest of the file along with the mirrors:

```bash
hydra --metalink https://example.com/big.iso.meta4
```

If a mirror fails, changes the file or stops serving ranges during the download, the other mirrors finish it.

## Continue a download

Run the same command again with `-C -`:

```bash
hydra -C - -LO https://example.com/big.iso
```

An unfinished parallel download has a small `big.iso.hydra` file next to it, which records the parts that arrived. Hydra compares the `ETag` or date first and starts over if the file on the server has changed. The record is deleted when the download completes.

## Check what arrived

```bash
hydra --checksum sha256:DIGEST -LO https://example.com/big.iso
```

A wrong digest gives exit status 1. `sha512:`, `sha1:` and `md5:` work too. `--print-checksum` prints the SHA-256 of what was downloaded, and `hydra checksum URL` shows the digests a server publishes.

To find and repair damage in part of a large file, see [integrity](manual.html#INTEGRITY) in the manual.

## Send data and headers

These work exactly as in curl:

```bash
hydra --json '{"name":"x"}' https://example.com/api
```

```bash
hydra -d name=x -d size=2 https://example.com/form
```

```bash
hydra -F file=@photo.jpg https://example.com/upload
```

```bash
hydra -H 'Authorization: Bearer TOKEN' https://example.com/private
```

## Logins and cookies

`-u name:password` sends a login, `-n` reads it from `~/.netrc`, and `-b` and `-c` read and write cookie files. For a file behind a website login you can use the session your browser already has:

```bash
hydra --cookies-from-browser firefox -LO https://example.com/members/big.iso
```

Only the cookies for that site are used. Read [browser cookies and session safety](#browser-cookies-and-session-safety) before you put cookies in a script or a file.

## Proxies

```bash
hydra -x socks5h://127.0.0.1:1080 -LO https://example.com/big.iso
```

HTTP, SOCKS4, SOCKS4a and SOCKS5 proxies work. For `ftp://` use a SOCKS proxy: with an HTTP proxy the command stops instead of connecting directly. `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY` are read from the environment.

## Use it in scripts

`-w` prints details after a transfer, with curl's variables:

```bash
hydra -sS -o /dev/null -w '%{http_code} %{time_total}\n' https://example.com/
```

`--report` prints a JSON report of a download: size, time, speed, connections, digest and whether it succeeded. The fields are listed under [report](manual.html#REPORT).

```bash
hydra -s --report -LO https://example.com/big.iso
```

| Exit status | Meaning |
|---|---|
| 0 | Everything was transferred, and any checksum matched |
| 1 | Unsupported protocol, or a parallel download failed |
| 2 | Wrong command line, or an option that is refused |
| 6, 7 | The host could not be found, or the connection could not be made |
| 22 | The server answered 400 or above and `-f` was given |
| 28 | A time limit was reached |
| 60 | The certificate could not be verified |
| 130 | Interrupted |

These are curl's codes. The [manual](manual.html#EXIT_STATUS) has more of them.

## The queue

`hydra interactive` opens a full-screen queue where you can add, pause, resume and reorder downloads. It is saved between runs.

```bash
hydra interactive
```

## Coming from curl

Replace curl with `hydra`. Names, letters, output and exit codes are the same, and `~/.curlrc` is read. The differences worth knowing:

- HTTP requests use HTTP/1.1. `--http2` and `--http3` are accepted, and the transfer uses HTTP/1.1.
- An option that Hydra cannot honour, such as `--ntlm`, stops with exit status 2 or 4 and a message. It is never ignored. These options are marked in `hydra --help all`.
- Protocols other than HTTP, HTTPS, FTP and `file://` are not supported. Uploading works over HTTP and HTTPS.

## Coming from wget

Start the command with `--compat wget`, and it is read the way wget reads it:

```bash
hydra --compat wget -c https://example.com/big.iso
```

`hydra compat-link` creates wget and curl links to Hydra, so existing scripts use it. Options that need a crawler, such as `-r` and `--mirror`, are refused with a message.

## Browser cookies and session safety

After you log in, a website gives your browser a cookie with a long random value. From then on that value is the proof that you are you. The site does not ask for your password again, or for the code from your phone. Whoever has the cookie is logged in as you, until the session ends. Taking it over is called session hijacking, or cookie hijacking.

Hydra can use such a session, because many downloads are behind a login. This section explains exactly what it does with it, and how to keep it to yourself.

### Use the session of your own browser

```bash
hydra --cookies-from-browser firefox -LO https://example.com/members/big.iso
```

This reads the cookie file of a browser on the same computer, in your own user account. Log in to the site with that browser first.

| Name | Browser |
|---|---|
| `firefox`, `librewolf`, `zen` | Firefox and browsers based on it |
| `chrome`, `chromium`, `edge`, `brave`, `vivaldi`, `opera` | Chrome and browsers based on Chromium |
| `safari` | Safari, on macOS only |

To use another profile than the default one, add it after a colon:

```bash
hydra --cookies-from-browser firefox:work -LO https://example.com/members/big.iso
```

```bash
hydra --cookies-from-browser 'chrome:Profile 1' -LO https://example.com/members/big.iso
```

For Firefox, give the profile's name or part of it. For Chrome and its relatives, give the name of the profile's folder, which `chrome://version` shows as the end of "Profile Path". Safari has a single store.

**What is read.** Hydra copies the cookie database to a temporary folder that only you can open, reads the copy and deletes it. The browser can stay open and its own file is not changed. Hydra then keeps the cookies that belong to the host you are downloading from, and discards all others and those that have expired.

**What the system may ask.** Firefox and Safari store cookie values unencrypted. Chrome and its relatives encrypt them, and Hydra has to ask your system for the key:

| System | What happens |
|---|---|
| macOS | The keychain may ask you to allow access to the browser's "Safe Storage" item. If you refuse, the download stops |
| Linux | The key comes from your desktop's keyring, through `secret-tool` |
| Windows | Windows unlocks the key for your user account. Cookies that newer Chrome versions tie to the browser itself cannot be read |

On macOS the browser's folder may be protected as well. The message then names the file and asks you to grant Full Disk Access to your terminal. That right covers all your files, so take it away again when you no longer need it.

**When it does not work**

| Message or result | What to do |
|---|---|
| `unknown browser` | Use one of the names above |
| `no … profile found` | Check the profile name. The message shows where Hydra looked |
| `cannot be read by this process` | On macOS, grant Full Disk Access. Elsewhere, check who owns the file |
| `cookies are encrypted and …` | The system did not hand out the key. Unlock the keyring and try again |
| The login page is saved, or the status is 403 | The session has expired, or the cookies could not be read. Log in again, or try Firefox |

### Which cookies are sent where

- A cookie from a browser or a cookie file goes only to the site and path it belongs to. A cookie marked `Secure` is sent over HTTPS only.
- After a redirect, the choice is made again for the new host. Your cookies do not follow to another site.
- `--cookies-from-browser` reads cookies for the first host you download from, and for no other host in the same command.
- Text you give with `-b 'name=value'` goes to every URL you name on the command line (with `--mirrors` only to the first host), and not to other hosts after a redirect. `--location-trusted` changes that: it sends logins and cookies on to every host.
- A `Cookie` header set with `-H` goes to every URL you name. With `--mirrors` that is every mirror.
- With `--metalink`, logins and cookies go to the host of the document only. The mirrors it names do not receive them, unless a cookie from a file belongs to that mirror. For a document on your own disk, no host receives them.
- Other headers you set with `-H`, such as `X-Api-Key`, go to every host, also after a redirect and to the mirrors of a document.

### Which files can contain them

| Place | Contains |
|---|---|
| The file from `-c` | All cookies of the session, those from the browser included |
| `-v`, `--trace`, `--trace-ascii`, `-i`, `-D` | Cookies as they are sent or received. Hydra does not hide them |
| Your shell history and the list of running programs | Everything you type after `-b` or `-H` |
| The `.hydra` file of an unfinished download | The address of the file, and no cookies. Some addresses contain a secret themselves |
| The queue of `hydra interactive` and the output of `--report` | The address, and no cookies |

### Keep a session in a file

A cookie file is better than text on the command line, because the values do not end up in your history. Create it so that only you can read it, and delete it when you are done:

```bash
(umask 077; touch session.txt)
```

```bash
hydra -c session.txt --data-urlencode password@password.txt -d user=ada https://example.com/login
```

```bash
hydra -b session.txt -LO https://example.com/members/big.iso
```

```bash
rm session.txt
```

### How sessions get stolen

- **Malware.** Programs that steal cookies read the files of every browser on the computer. This is the most common way today.
- **Unencrypted connections.** Over plain HTTP, everyone on the path can read the cookie, for example in a public Wi-Fi network.
- **Faults in the website.** Injected script can read cookies that the site did not mark `HttpOnly`.
- **Phishing pages** that pass your login on to the real site and keep the cookie.
- **Files that were shared by mistake:** a cookie file in a repository, a trace in a bug report, a command in a chat, the log of a build server.

Two-factor login does not help against this, because the cookie is issued after it.

### How to protect yourself

- Use HTTPS. `--proto =https --proto-redir =https` makes Hydra refuse everything else.
- Give each task the smallest access that works. An access token that only reads one project is better than your whole session, so prefer it if the site offers one.
- Use a separate browser profile for downloads, logged in to only the sites you need.
- Treat a cookie file as a password: `chmod 600`, never in a repository, a shared folder or a backup you do not control.
- Remove `Cookie`, `Set-Cookie` and `Authorization` lines before you show a log to anyone.
- Never send a cookie file to someone who offers to help with a download, and do not use one that you were given.
- Log out on the website when you are finished. That ends the session on the server and makes every copy of the cookie useless. Deleting the file does not.
- If a cookie has leaked, log out of all sessions in the account's security settings, then change the password.

Use this only for your own accounts, and for files those accounts may download. Many sites limit automated downloads in their terms.
