---
title: Features
description: What Hydra supports: parallel and multi-source downloads, protocols, proxies, authentication, integrity checks, and embedding.
---
# Features

## Parallel downloads

- **Several connections for one file**, opened automatically when a file is large enough and the server allows it
- **Work is never fixed.** Unfinished parts move from slow connections to fast ones for as long as the download runs
- **No waiting between parts.** The next request goes out while data is still arriving, so its round trip is hidden
- **Connections that slow down** are found from their own history, well before a timeout
- **A server that limits clients** is respected: refused connections are given up and the rest carry on
- **Direct writes.** Every part is written to its place in the file, so memory use does not grow with the file

### How the engine divides a file

Most parallel downloaders cut a file into chunks. Small chunks spread work evenly but cost a request each. Large chunks are cheap, but one on a slow connection holds up the end.

Hydra does not have to choose. An HTTP client can stop reading a range at any point, without telling the server. So each connection starts with a large part, and when one falls behind, the end of its part is given to a faster connection. The cost is one request for each correction, not one for each chunk.

The request for that new part goes out before the faster connection has finished its old one. The time the request takes to travel is hidden behind bytes that are still arriving.

## Several sources

- Ranges from many mirrors at the same time, with the fast ones doing more
- Mirrors must prove that they hold the same file, by size and `ETag` or by a Metalink digest
- The version is checked on every response, so a file replaced during a download is never mixed with the old one
- Metalink 3 and 4 documents, with choice of location, language and system
- Spare mirrors take over from ones that fail

## Files

- Continue after an interruption, a lost connection or a restart
- Verify with SHA-256, SHA-512, SHA-1 or MD5
- Per-chunk digests that find and refetch only the damaged part
- Reed–Solomon parity files that repair damage later without the server
- List the contents of a remote ZIP archive without downloading it
- Sort finished files into folders by what they contain

## Protocols and network

- HTTP/1.1 and HTTPS with TLS 1.2 and 1.3
- FTP downloads, with passive mode and resuming
- `file://`
- HTTP proxies with CONNECT, and SOCKS4, SOCKS4a and SOCKS5
- IPv4 and IPv6, and Unix domain sockets
- Speed limits for the whole download

## Requests

- Every HTTP method, with form, multipart, JSON and raw bodies
- Basic, Digest and Bearer authentication, `.netrc`, and client certificates
- Cookie files, and cookies from an installed browser
- Redirects, retries, conditional requests and compression
- curl's URL patterns, config files and `--write-out` variables

## Command line

- curl's options, letters, output and exit codes
- A wget mode
- A full-screen queue that can go on in the background
- JSON reports for scripts
- Completions for bash, zsh, fish, PowerShell and elvish

## Library

- A stable C interface, [libhydra](libhydra/), checked for compatibility on every change
- Prebuilt for Linux, macOS, Windows, Android and iOS
- Jobs that survive a restart of the program that started them
- MIT or Apache 2.0

## Not supported

Hydra does not speak HTTP/2 or HTTP/3 yet, and has no SFTP, no FTP uploads and no recursive website downloads. Kerberos, NTLM and Negotiate logins are refused with a message.
