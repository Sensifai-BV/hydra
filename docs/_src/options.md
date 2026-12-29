## Every option {#every-option}

Every flag and switch of the `hydra` command, grouped by what it is for. Type in the box to narrow the list.

- **Letters combine.** `-sSL` is `-s -S -L`, and a value can follow directly, as in `-ofile`.
- **Switches turn off with `--no-`.** `--no-location` undoes an earlier `--location`, for example one from your `~/.curlrc`.
- **The last value wins** when an option that takes a single value is repeated. Headers, data and form fields add up.
- **A long option takes its value** after a space or after `=`.
- **Options marked *Hydra only*** are not known to curl.

Some options describe the connection in a way that only a single connection can honour, such as a client certificate or `--max-time`. A download that uses one of them still works, over one connection. The entries say so.

## Saving files

### output
Saves the response under a name you choose. `-` means standard output. Give one `-o` for each URL when there are several. With a URL pattern, `#1` stands for the part that the first pattern matched.

```bash
hydra -L -o latest.tar.gz https://example.com/archive.tar.gz
```

### remote-name
Saves the response under the last part of the URL. The option counts for one URL, so repeat it for each.

```bash
hydra -LO https://example.com/archive.tar.gz
```

### remote-name-all
Works like `-O` for every URL that has no output of its own.

```bash
hydra --remote-name-all https://example.com/a.zip https://example.com/b.zip
```

### remote-header-name
Together with `-O`, uses the file name the server suggests in `Content-Disposition`. Folders in that name are dropped. A file that already exists is not overwritten; the command ends with status 23.

```bash
hydra -OJ https://example.com/download?id=42
```

### output-dir
Puts the files in this folder. The folder has to exist unless you add `--create-dirs`.

```bash
hydra --output-dir downloads -O https://example.com/archive.zip
```

### create-dirs
Creates the folders that the output path needs.

```bash
hydra --create-dirs -o data/2026/report.pdf https://example.com/report.pdf
```

### create-file-mode
Sets the permissions of new files, as an octal number. It has no effect on Windows.

```bash
hydra --create-file-mode 0600 -O https://example.com/private.pdf
```

### no-clobber
Keeps a file that is already there. The new one gets a number: `report.pdf.1`, then `report.pdf.2`.

```bash
hydra --no-clobber -O https://example.com/report.pdf
```

### remote-time
Gives the saved file the date the server reports, not the time of the download.

```bash
hydra -R -O https://example.com/archive.zip
```

### remove-on-error
Deletes the unfinished file when a transfer fails. Leave it out if you want to continue later.

```bash
hydra --remove-on-error -O https://example.com/archive.zip
```

### sort-by-type
Moves the finished file into a folder for its kind, such as `Video`, `Compressed` or `Documents`. The kind is told from the contents, not from the name. `hydra formats` lists what is recognised.

```bash
hydra --sort-by-type --output-dir downloads -O https://example.com/archive.zip
```

### no-save
Downloads and measures, and writes no file. Use it to test a server or to get a digest.

```bash
hydra --no-save --print-checksum https://example.com/big.iso
```

### preview
Lists the files inside a remote ZIP archive. Only the index at the end of the archive is fetched. Other archive formats are not supported.

```bash
hydra --preview https://example.com/release.zip
```

## Parallel downloads and mirrors

### connections
Sets how many connections one download uses. The default is up to 4, and `1` turns parallel downloading off. More connections help when each one is held back by distance or by a limit on the server.

```bash
hydra --connections 8 -O https://example.com/big.iso
```

### adaptive
Starts with one connection and adds more only while they make the download faster. `--connections` becomes the upper limit.

```bash
hydra --adaptive --connections 8 -O https://example.com/big.iso
```

### polite
Uses one connection for each host. Choose it for small servers run by volunteers.

```bash
hydra --polite -O https://example.com/big.iso
```

### max-total-connections
Limits the connections to all hosts together. The default is 16. It matters most with a long list of mirrors.

```bash
hydra --mirrors --max-total-connections 6 -o big.iso https://a.example/big.iso https://b.example/big.iso
```

### mirrors
Treats all URLs as copies of one file and takes parts from each. The copies must agree on the size and on a strong `ETag`; one that differs is dropped, with the reason printed. Headers and logins you give are sent to every URL you name.

```bash
hydra --mirrors -o big.iso https://a.example/big.iso https://b.example/big.iso
```

### parallel
Transfers several URLs at the same time. This is about many files; one large file is split without it.

```bash
hydra -Z --remote-name-all https://example.com/a.zip https://example.com/b.zip
```

### parallel-max
Sets how many files `--parallel` transfers at once. The default is 50 and the most is 300.

```bash
hydra -Z --parallel-max 4 --remote-name-all https://example.com/part[1-20].zip
```

### parallel-immediate
curl uses it to open new connections without waiting to share one. Hydra always does so.

```bash
hydra -Z --parallel-immediate --remote-name-all https://example.com/a.zip https://example.com/b.zip
```

### metalink
Reads the URL or local file as a Metalink document, which names a file's mirrors, size and digest. A name ending in `.meta4` or `.metalink` is recognised by the parallel-download options without it. Logins and cookies go to the host of the document only, not to the mirrors it names.

```bash
hydra --metalink https://example.com/big.iso.meta4
```

### metalink-file
Fetches one of the files a Metalink document describes. Without it all of them are fetched, one after another.

```bash
hydra --metalink --metalink-file big.iso https://example.com/release.meta4
```

### metalink-location
Prefers mirrors in these countries, best first, as two-letter codes. The others stay in reserve.

```bash
hydra --metalink --metalink-location de,nl https://example.com/big.iso.meta4
```

### metalink-language metalink-os metalink-version
Pick the files of a Metalink document that match a language, a system or a version. A file that does not state one still matches.

```bash
hydra --metalink --metalink-os linux --metalink-language en --metalink-version 2.0 https://example.com/app.meta4
```

### metalink-preferred-protocol
Prefers mirrors that use `http`, `https` or `ftp`. HTTP mirrors come first by default. `none` follows the order in the document.

```bash
hydra --metalink --metalink-preferred-protocol https https://example.com/big.iso.meta4
```

### no-follow-metalink
Saves a Metalink document itself, where Hydra would have downloaded the file it describes.

```bash
hydra --no-follow-metalink -o big.meta4 https://example.com/big.iso.meta4
```

## Continuing, limits and retries

### continue-at
Continues a download. With `-` Hydra works out where to go on; a number skips that many bytes. The server has to support ranges.

```bash
hydra -C - -O https://example.com/big.iso
```

### range
Asks for part of a file: `0-499` is the first 500 bytes, `500-` everything after them, `-500` the last 500. Uses one connection.

```bash
hydra -r 0-1023 -o start.bin https://example.com/big.iso
```

### limit-rate
Limits the speed of the whole download, in bytes per second. `K`, `M` and `G` can follow the number.

```bash
hydra --limit-rate 2M -O https://example.com/big.iso
```

### max-filesize
Refuses a file that is larger than this, with status 63. `K`, `M` and `G` work here too.

```bash
hydra --max-filesize 100M -O https://example.com/archive.zip
```

### max-time
Ends the transfer after this many seconds, finished or not, with status 28. Decimals are allowed. Uses one connection.

```bash
hydra -m 30 https://example.com/api
```

### connect-timeout
Limits the time for making the connection, in seconds. The transfer itself is not limited.

```bash
hydra --connect-timeout 5 https://example.com/
```

### speed-limit speed-time
Give up when the speed stays below `-Y` bytes per second for `-y` seconds. The defaults are 1 byte and 30 seconds when you give only one of them. Uses one connection.

```bash
hydra -Y 1000 -y 20 -O https://example.com/big.iso
```

### retry
Tries again this many times after a timeout or a status of 408, 429, 500, 502, 503 or 504. The wait starts at one second and doubles each time, and a longer `Retry-After` from the server is respected.

```bash
hydra --retry 5 -O https://example.com/archive.zip
```

### retry-delay
Waits a fixed number of seconds between attempts, in place of the doubling wait.

```bash
hydra --retry 5 --retry-delay 3 -O https://example.com/archive.zip
```

### retry-max-time
Starts no new attempt after this many seconds.

```bash
hydra --retry 10 --retry-max-time 120 -O https://example.com/archive.zip
```

### retry-connrefused
Also retries when the server refuses the connection. Useful while a service is starting.

```bash
hydra --retry 10 --retry-connrefused http://localhost:8080/health
```

### retry-all-errors
Also retries after every other error. Be careful with requests that change something, because they may be sent twice.

```bash
hydra --retry 3 --retry-all-errors -O https://example.com/archive.zip
```

### rate
Limits how often requests start when there are several URLs: `10/m` is ten a minute. The units are `s`, `m`, `h` and `d`, and an hour is meant when there is none.

```bash
hydra --rate 30/m --remote-name-all https://example.com/page[1-90].html
```

## Checking files

### checksum
Compares the finished file with a digest and ends with status 1 when they differ. Write `sha256:`, `sha512:`, `sha1:` or `md5:` before the digest. A digest alone is recognised by its length.

```bash
hydra --checksum sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef -O https://example.com/big.iso
```

### print-checksum
Prints the SHA-256 of what was downloaded.

```bash
hydra --print-checksum -O https://example.com/big.iso
```

### emit-manifest
Writes a file with one digest for each chunk of the download. With it, later damage can be found and repaired chunk by chunk.

```bash
hydra --emit-manifest big.manifest -O https://example.com/big.iso
```

### chunk-size
Sets the chunk size of that manifest in bytes. The default is 4 MiB. Smaller chunks make repairs cheaper and the manifest longer.

```bash
hydra --emit-manifest big.manifest --chunk-size 1048576 -O https://example.com/big.iso
```

### chunk-digests
Checks each chunk against a manifest as it arrives, and fetches a wrong one again.

```bash
hydra --chunk-digests big.manifest -O https://example.com/big.iso
```

### etag-save
Stores the version tag the server gives the file, for use with `--etag-compare`.

```bash
hydra --etag-save feed.etag -o feed.xml https://example.com/feed.xml
```

### etag-compare
Sends a stored tag, so that the server answers 304 without a body when nothing has changed. Use the same file for both options to keep a copy fresh.

```bash
hydra --etag-compare feed.etag --etag-save feed.etag -o feed.xml https://example.com/feed.xml
```

### time-cond
Downloads only when the file on the server is newer than a date, or newer than a local file you name. A `-` in front asks for older. Uses one connection.

```bash
hydra -z feed.xml -o feed.xml https://example.com/feed.xml
```

### ignore-content-length
Reads until the server closes the connection and ignores the length it announced. For servers that announce a wrong one. Uses one connection.

```bash
hydra --ignore-content-length -o log.txt http://example.com/log.txt
```

## URLs and requests

### url
Names a URL. It is the same as writing the URL alone, and useful in config files.

```bash
hydra --url https://example.com/
```

### input-file
Reads URLs from a file, one on each line. Empty lines and lines that start with `#` are skipped, and `-` reads standard input.

```bash
hydra --remote-name-all --input-file urls.txt
```

### globoff
Takes `[]` and `{}` in a URL literally. Without it, `[1-3]` and `{a,b}` stand for several URLs.

```bash
hydra -g 'https://example.com/search?tag[]=new'
```

### next
Starts a new request with its own options. Only settings for the whole command, such as `-s`, `-v` and `-Z`, carry over.

```bash
hydra https://example.com/a --next -d x=1 https://example.com/b
```

### request
Uses this method, whatever the other options suggest. It stays the same after a redirect. `-d`, `-F`, `-T` and `-I` choose the right method on their own, so it is needed for methods such as `DELETE`.

```bash
hydra -X DELETE https://example.com/api/items/7
```

### head
Asks for the headers only.

```bash
hydra -I https://example.com/archive.zip
```

### get
Moves the data from `-d` into the URL and sends a GET.

```bash
hydra -G -d q=hydra -d page=2 https://example.com/search
```

### url-query
Adds a part to the query of the URL and encodes its value. It works next to `-d`, and a `+` in front adds the text as it is.

```bash
hydra --url-query 'q=two words' https://example.com/search
```

### request-target
Sends this text as the target of the request, in place of the path. For testing servers and proxies.

```bash
hydra -X OPTIONS --request-target '*' http://localhost:8080/
```

### path-as-is
Keeps `/../` and `/./` in the path. They are normally resolved before the request.

```bash
hydra --path-as-is http://localhost:8080/files/../status
```

### location
Follows redirects. Logins and cookies you give by hand are not sent on to another host.

```bash
hydra -LO https://example.com/latest
```

### location-trusted
Follows redirects and sends the login to every host on the way. Use it only when you trust them all.

```bash
hydra --location-trusted -u ada https://example.com/latest
```

### max-redirs
Limits the redirects to follow. The default is 50 and `-1` removes the limit. Going over it ends with status 47.

```bash
hydra -L --max-redirs 3 https://example.com/
```

### post301 post302 post303
Send a POST again as a POST after a 301, 302 or 303 answer. Without them it becomes a GET, as in browsers.

```bash
hydra -L --post301 --post302 -d x=1 https://example.com/form
```

### http1.1
Uses HTTP/1.1. This is what Hydra always does.

```bash
hydra --http1.1 https://example.com/
```

### http1.0
Uses HTTP/1.0, for very old servers. Uses one connection.

```bash
hydra --http1.0 http://localhost:8080/
```

### http2 http3
Accepted so that existing commands run. A note tells you that the transfer uses HTTP/1.1.

```bash
hydra --http2 https://example.com/
```

### http0.9
Accepts an answer that has no headers at all. Such answers are refused otherwise.

```bash
hydra --http0.9 http://localhost:8080/
```

### proto
Lists the protocols that may be used. `=https` allows only that one, `-ftp` removes one, and `all` stands for all.

```bash
hydra --proto =https -LO https://example.com/archive.zip
```

### proto-redir
Lists the protocols that a redirect may lead to. `=https` stops a redirect to unencrypted HTTP.

```bash
hydra -L --proto-redir =https -O https://example.com/archive.zip
```

### proto-default
Sets the protocol for URLs that do not name one. Without it, `http` is assumed.

```bash
hydra --proto-default https example.com
```

### disallow-username-in-url
Refuses a URL that contains a user name, with status 67. A guard for scripts that take URLs from elsewhere.

```bash
hydra --disallow-username-in-url https://example.com/
```

## Data and forms

### data data-ascii
Send data with a POST, as a web form does. Several are joined with `&`. `@file` reads the data from a file and drops its line breaks.

```bash
hydra -d name=ada -d role=admin https://example.com/form
```

### data-raw
Works like `-d`, and an `@` at the start has no special meaning.

```bash
hydra --data-raw '@ada' https://example.com/mentions
```

### data-binary
Works like `-d`, and a file read with `@` is sent unchanged, line breaks included.

```bash
hydra --data-binary @photo.raw https://example.com/upload
```

### data-urlencode
Encodes the value before it is sent. In `name=value` only the value is encoded, and `name@file` reads it from a file.

```bash
hydra --data-urlencode 'comment=50% off & more' https://example.com/form
```

### json
Sends JSON and sets both the `Content-Type` and the `Accept` header. `@file` reads it from a file.

```bash
hydra --json '{"name":"ada"}' https://example.com/api/users
```

### form
Sends a multipart form, the way a browser uploads files. `@` attaches a file and `<` uses a file's contents as the value. `;type=` and `;filename=` can follow.

```bash
hydra -F title=Holiday -F 'photo=@photo.jpg;type=image/jpeg' https://example.com/upload
```

### form-string
Adds a form field whose value is taken literally, even when it starts with `@` or `<`. Use it for values you did not write yourself.

```bash
hydra --form-string 'note=@home' https://example.com/form
```

### form-escape
Escapes quotes in field and file names with a backslash, where percent codes are the default.

```bash
hydra --form-escape -F 'a"b=1' https://example.com/form
```

### upload-file
Uploads a file with PUT. A URL that ends in `/` gets the file's name added, and `-` uploads standard input. It works with HTTP and HTTPS.

```bash
hydra -T report.pdf https://example.com/files/
```

### crlf
Turns line feeds into carriage return and line feed while uploading.

```bash
hydra --crlf -T notes.txt https://example.com/files/
```

### expect100-timeout
For large uploads the server is asked first whether it wants the data. This is how many seconds to wait for its answer; the default is 1.

```bash
hydra --expect100-timeout 3 -T report.pdf https://example.com/files/
```

## Headers, cookies and content

### header
Adds a request header, or replaces one Hydra would send. `Name:` with nothing after it removes a header, `Name;` sends an empty one, and `@file` reads headers from a file.

```bash
hydra -H 'Accept: application/json' -H 'X-Trace: 1' https://example.com/api
```

### user-agent
Sets the name the client gives itself. The default is `hydra/` and the version.

```bash
hydra -A 'my-script/1.0' https://example.com/
```

### referer
Sets the page the request says it comes from. With `;auto` at the end, each redirect names the page before it.

```bash
hydra -e https://example.com/downloads -O https://example.com/archive.zip
```

### compressed
Asks for a compressed answer and unpacks it. gzip and deflate are supported.

```bash
hydra --compressed https://example.com/large.json
```

### raw
Passes the body on exactly as it arrives, without undoing chunked or compressed encoding. Uses one connection.

```bash
hydra --raw https://example.com/stream
```

### cookie
Sends cookies. Text with a `=` is sent as written; anything else is the name of a cookie file to read. Text ends up in your shell history, so prefer a file for a login. See [browser cookies and session safety](#browser-cookies-and-session-safety).

```bash
hydra -b cookies.txt https://example.com/account
```

### cookie-jar
Writes all cookies to this file at the end, in the format curl and wget use. Give the same file to `-b` and `-c` to keep a session. Treat the file as a password.

```bash
hydra -b cookies.txt -c cookies.txt -d user=ada https://example.com/login
```

### junk-session-cookies
Skips cookies without an expiry date when a file is read, as if the browser had been restarted.

```bash
hydra -j -b cookies.txt https://example.com/
```

### cookies-from-browser
Uses the cookies your own browser holds for the first host you download from. Name a browser, and a profile after a colon if you want another than the default one. See [browser cookies and session safety](#browser-cookies-and-session-safety).

```bash
hydra --cookies-from-browser firefox:work -LO https://example.com/members/big.iso
```

## Logins

### user
Logs in with a name and password. Leave the password out and Hydra asks for it, which keeps it out of your shell history.

```bash
hydra -u ada https://example.com/private
```

### basic
Sends the login in the simplest form. This is the default. Use it with HTTPS only.

```bash
hydra --basic -u ada:secret https://example.com/private
```

### digest
Answers the server's challenge without sending the password itself.

```bash
hydra --digest -u ada:secret https://example.com/private
```

### anyauth
Asks the server first and then uses Digest or Basic, whichever it offers.

```bash
hydra --anyauth -u ada:secret https://example.com/private
```

### oauth2-bearer
Sends an access token as `Authorization: Bearer`.

```bash
hydra --oauth2-bearer "$TOKEN" https://example.com/api
```

### netrc
Takes the login for the host from `~/.netrc`.

```bash
hydra -n https://example.com/private
```

### netrc-file
Takes the login from this file.

```bash
hydra --netrc-file work.netrc https://example.com/private
```

### netrc-optional
Uses `~/.netrc` only when neither the command nor the URL has a login.

```bash
hydra --netrc-optional https://example.com/private
```

## Certificates and TLS

Hydra uses TLS 1.2 and 1.3 and verifies every certificate.

### insecure
Accepts any certificate. Anyone on the path can then read and change the transfer, so use it only against your own test servers.

```bash
hydra -k https://localhost:8443/
```

### cacert
Trusts the authorities in this PEM file and no others. Uses one connection.

```bash
hydra --cacert company-ca.pem https://intranet.example/
```

### capath
Trusts the authorities in the PEM files of this folder and no others. Uses one connection.

```bash
hydra --capath ./authorities https://intranet.example/
```

### cert
Presents a client certificate, for servers that ask for one. The file is PEM unless `--cert-type` says otherwise, and it may hold the key too. Uses one connection.

```bash
hydra --cert client.pem --key client.key https://intranet.example/
```

### key
Names the private key for `--cert`. The key must not have a passphrase.

```bash
hydra --cert client.pem --key client.key https://intranet.example/
```

### cert-type key-type
Say whether the certificate and the key are `PEM` or `DER`. Other formats end with status 58.

```bash
hydra --cert client.der --cert-type DER --key client.key.der --key-type DER https://intranet.example/
```

### pinnedpubkey
Accepts the server only if its public key matches: `sha256//` and the digest in base64, several with `;` between them, or a file with the key. A mismatch ends with status 90. Uses one connection.

```bash
hydra --pinnedpubkey 'sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=' https://example.com/
```

### tlsv1 tlsv1.0 tlsv1.1 tlsv1.2
Set the lowest TLS version to accept. Hydra never goes below 1.2, so all four mean 1.2 or newer.

```bash
hydra --tlsv1.2 https://example.com/
```

### tlsv1.3
Accepts TLS 1.3 only. Uses one connection.

```bash
hydra --tlsv1.3 https://example.com/
```

### tls-max
Sets the highest version: `1.2`, `1.3` or `default`. Uses one connection.

```bash
hydra --tls-max 1.2 https://example.com/
```

### no-alpn
Leaves out the part of the TLS handshake that negotiates the HTTP version. Uses one connection.

```bash
hydra --no-alpn https://example.com/
```

### no-npn no-sessionid false-start ssl-allow-beast ssl-auto-client-cert ssl-no-revoke ssl-revoke-best-effort sslv2 sslv3 egd-file random-file
These adjust other TLS libraries, or ask for protocol versions that are no longer safe. Hydra's TLS has none of these settings.

```bash
hydra --false-start https://example.com/
```

## Proxy options

### proxy
Sends requests through a proxy. `http://`, `socks4://`, `socks4a://`, `socks5://` and `socks5h://` work, and `http` is assumed. A proxy that itself speaks HTTPS is refused with status 4.

```bash
hydra -x http://proxy.example:3128 https://example.com/
```

### noproxy
Lists hosts to reach directly. `*` stands for all of them.

```bash
hydra -x http://proxy.example:3128 --noproxy localhost,intranet.example https://intranet.example/
```

### proxy-user
Logs in to the proxy. Leave the password out to be asked for it.

```bash
hydra -x http://proxy.example:3128 -U ada https://example.com/
```

### proxy-basic proxy-anyauth
Choose how to log in to the proxy. Basic is the only method Hydra has, so both use it.

```bash
hydra -x http://proxy.example:3128 --proxy-basic -U ada:secret https://example.com/
```

### proxy-header
Adds a header for the proxy only. Uses one connection.

```bash
hydra -x http://proxy.example:3128 --proxy-header 'X-Team: data' https://example.com/
```

### proxytunnel
Opens a tunnel through the proxy for plain HTTP too. HTTPS always uses one. Uses one connection.

```bash
hydra -p -x http://proxy.example:3128 http://example.com/
```

### proxy1.0
Names an HTTP proxy that is addressed with HTTP/1.0.

```bash
hydra --proxy1.0 proxy.example:3128 https://example.com/
```

### suppress-connect-headers
Leaves the proxy's own answer out of the output of `-i` and `-D`.

```bash
hydra -i --suppress-connect-headers -x http://proxy.example:3128 https://example.com/
```

### socks4 socks5
Use a SOCKS proxy. Your computer looks up the host name.

```bash
hydra --socks5 127.0.0.1:1080 https://example.com/
```

### socks4a socks5-hostname
Use a SOCKS proxy that also looks up the host name, so the name does not appear in your own DNS traffic. Tor needs this.

```bash
hydra --socks5-hostname 127.0.0.1:9050 https://example.com/
```

### socks5-basic
Asks for a SOCKS5 login with name and password. Hydra does that whenever the proxy address has a login.

```bash
hydra --socks5-basic --socks5 ada:secret@127.0.0.1:1080 https://example.com/
```

### haproxy-protocol
Sends a PROXY protocol line first, for testing servers that sit behind HAProxy. Uses one connection.

```bash
hydra --haproxy-protocol http://localhost:8080/
```

### haproxy-clientip
Sends the PROXY protocol line with this client address. Uses one connection.

```bash
hydra --haproxy-clientip 192.0.2.7 http://localhost:8080/
```

### proxy-ca-native proxy-cacert proxy-capath proxy-cert proxy-cert-type proxy-ciphers proxy-crlfile proxy-http2 proxy-insecure proxy-key proxy-key-type proxy-pass proxy-pinnedpubkey proxy-ssl-allow-beast proxy-ssl-auto-client-cert proxy-tls13-ciphers proxy-tlsauthtype proxy-tlspassword proxy-tlsuser proxy-tlsv1
These configure the TLS connection to an HTTPS proxy. Hydra does not support that kind of proxy.

```bash
hydra --proxy-insecure -x http://proxy.example:3128 https://example.com/
```

### proxy-service-name socks5-gssapi-nec socks5-gssapi-service
These configure Kerberos logins at a proxy, which Hydra does not have.

```bash
hydra --proxy-service-name http -x http://proxy.example:3128 https://example.com/
```

## Connection and name lookup

### ipv4 ipv6
Use only IPv4 or only IPv6 addresses.

```bash
hydra -4 https://example.com/
```

### resolve
Uses the given address for a host and port, without asking DNS. TLS still checks the real name, so you can test a new server before switching to it. Uses one connection.

```bash
hydra --resolve example.com:443:192.0.2.10 https://example.com/
```

### connect-to
Connects to another host and port than the URL names. The request itself stays the same. Uses one connection.

```bash
hydra --connect-to example.com:443:staging.example:8443 https://example.com/
```

### interface
Sends from this local address. On Linux it can also be the name of a network device. Uses one connection.

```bash
hydra --interface 192.168.1.20 https://example.com/
```

### local-port
Sends from this local port, or from the first free one in a range. Uses one connection.

```bash
hydra --local-port 40000-40100 https://example.com/
```

### unix-socket
Connects to a Unix domain socket. The host in the URL is only used for the `Host` header. Uses one connection.

```bash
hydra --unix-socket /var/run/docker.sock http://localhost/version
```

### happy-eyeballs-timeout-ms keepalive-time no-keepalive tcp-fastopen tcp-nodelay
These tune how curl opens and keeps its connections. Hydra makes these choices itself.

```bash
hydra --tcp-nodelay https://example.com/
```

## FTP

Hydra downloads files over FTP, in passive mode. Uploads and listings are refused.

### ftp-pasv disable-epsv disable-eprt
Choose between the ways to open the data connection. Hydra always uses passive mode.

```bash
hydra --ftp-pasv -O ftp://ftp.example.com/pub/archive.zip
```

### ftp-create-dirs
Would create folders for an upload. FTP uploads are refused, so it changes nothing.

```bash
hydra --ftp-create-dirs -O ftp://ftp.example.com/pub/archive.zip
```

### append list-only quote use-ascii
Append to a remote file, list names, send FTP commands and convert text. The transfer stops because the result would not be what you asked for. With an HTTP URL they are ignored, as in this example.

```bash
hydra --use-ascii https://example.com/notes.txt
```

### ssl ssl-reqd ftp-ssl-control ftp-ssl-ccc ftp-ssl-ccc-mode
Ask for encryption on an FTP connection. Hydra has only plain FTP, and it does not send a password unencrypted when you asked for the opposite.

```bash
hydra --ssl-reqd https://example.com/archive.zip
```

### ftp-account ftp-alternative-to-user ftp-method ftp-port ftp-pret ftp-skip-pasv-ip
Change how the FTP client logs in, changes folders and connects.

```bash
hydra --ftp-method nocwd https://example.com/archive.zip
```

## Output and scripting

### silent
Prints neither progress nor errors.

```bash
hydra -s https://example.com/api
```

### show-error
Prints errors even with `-s`.

```bash
hydra -sS https://example.com/api
```

### fail
Ends with status 22 and prints no body when the server answers 400 or above. Without it, the error page counts as a normal answer.

```bash
hydra -fO https://example.com/archive.zip
```

### fail-with-body
Works like `-f`, and still gives you the error page. Useful with APIs that explain what went wrong.

```bash
hydra --fail-with-body https://example.com/api
```

### fail-early
Stops at the first URL that fails. Without it Hydra goes on, and the exit status is that of the last one.

```bash
hydra --fail-early -O https://example.com/a.zip -O https://example.com/b.zip
```

### progress-bar
Shows a simple bar in place of the table.

```bash
hydra -# -O https://example.com/big.iso
```

### no-progress-meter
Hides the progress and keeps warnings and errors.

```bash
hydra --no-progress-meter -O https://example.com/big.iso
```

### include
Prints the response headers before the body.

```bash
hydra -i https://example.com/
```

### dump-header
Writes the response headers to a file. `-` prints them.

```bash
hydra -D headers.txt -O https://example.com/archive.zip
```

### write-out
Prints text after each transfer, with values such as `%{http_code}`, `%{size_download}`, `%{time_total}` and `%{url_effective}`. `%{json}` prints them all, and `\n` is a line break.

```bash
hydra -s -o /dev/null -w '%{http_code} %{time_total}\n' https://example.com/
```

### report
Prints a JSON document about the download: size, time, speed, connections, digest and success. The [manual](manual.html#REPORT) lists the fields.

```bash
hydra -s --report -O https://example.com/big.iso
```

### verbose
Shows the connection and the headers in both directions. Cookies and logins are part of them, so remove those before you share the output.

```bash
hydra -v https://example.com/
```

### trace trace-ascii
Write everything that is sent and received to a file: `--trace` with hexadecimal, `--trace-ascii` as text only. `-` prints it. The file contains cookies, logins and data. Uses one connection.

```bash
hydra --trace-ascii trace.txt https://example.com/
```

### trace-time
Adds the time to each line of `-v` and of a trace.

```bash
hydra -v --trace-time https://example.com/
```

### stderr
Writes messages to a file and not to the terminal. `-` sends them to standard output.

```bash
hydra --stderr messages.txt -O https://example.com/archive.zip
```

### logfile
Writes the messages of a parallel download to a file.

```bash
hydra --logfile download.log -O https://example.com/big.iso
```

### no-buffer styled-output trace-config trace-ids
These change how curl prints. Hydra writes data as soon as it arrives and prints headers without styling.

```bash
hydra -N https://example.com/stream
```

## Configuration and help

### config
Reads options from a file, one on each line, with or without the dashes. `-` reads standard input. `~/.curlrc` is read this way at every start.

```bash
hydra -K nightly.conf
```

### disable
Skips `~/.curlrc`. It has to be the first option.

```bash
hydra -q https://example.com/
```

### variable
Sets a variable. `%NAME` takes it from the environment, and `name@file` from a file. Use it by writing `--expand-` before any long option that takes a value: `{{name}}` is replaced, and `{{name:url}}`, `:json`, `:b64` and `:trim` convert it.

```bash
hydra --variable user=ada --expand-url 'https://example.com/{{user}}'
```

### compat
Reads the rest of the command the way `curl` or `wget` would. It has to be the first option.

```bash
hydra --compat wget -c https://example.com/big.iso
```

### help
Prints the common options. `--help all` lists every one and `--help hydra` those that curl does not have.

```bash
hydra --help all
```

### manual
Prints the manual.

```bash
hydra --manual
```

### version
Prints the version, the protocols and the features.

```bash
hydra --version
```

## Options for other protocols

curl speaks protocols that Hydra does not. Its options for them are accepted, so a shared `~/.curlrc` keeps working, and have no effect.

### compressed-ssh hostpubmd5 hostpubsha256 pubkey
For SFTP and SCP.

```bash
hydra --compressed-ssh https://example.com/
```

### login-options mail-auth mail-from mail-rcpt mail-rcpt-allowfails sasl-authzid sasl-ir
For mail servers.

```bash
hydra --mail-from ada@example.com https://example.com/
```

### telnet-option tftp-blksize tftp-no-options
For Telnet and TFTP.

```bash
hydra --tftp-blksize 1024 https://example.com/
```

### delegation service-name
For Kerberos logins.

```bash
hydra --delegation none https://example.com/
```

### doh-cert-status doh-insecure
For looking up names over HTTPS.

```bash
hydra --doh-insecure https://example.com/
```

### tr-encoding
Asks for a compressed transfer, which few servers support. Use `--compressed`.

```bash
hydra --tr-encoding https://example.com/
```

## Refused options

Hydra knows these options and cannot do what they ask. It ends with exit status 2 and a message, because going on would give you something else than you wanted.

### negotiate ntlm ntlm-wb krb proxy-negotiate proxy-ntlm socks5-gssapi
Kerberos, NTLM and Negotiate logins are not supported. Use Basic or Digest over HTTPS, a bearer token or a client certificate where the server allows it.

### proxy-digest
Digest logins at a proxy are not supported. Use `--proxy-basic`.

### aws-sigv4
Signing requests for Amazon services is not supported. A presigned URL works.

### tlsauthtype tlsuser tlspassword
Logins inside the TLS handshake are not supported.

### pass
Private keys with a passphrase cannot be read. Give `--key` an unencrypted key that only you can read.

### engine
Hardware keys and other crypto engines are not supported.

### ciphers tls13-ciphers curves
The ciphers and key exchanges cannot be chosen. Hydra offers only current, safe ones.

### ca-native
The certificate store of the system cannot be selected. Export the authority you need and use `--cacert`.

### cert-status crlfile
Checking whether a certificate has been revoked is not supported.

### http2-prior-knowledge http3-only
These insist on a protocol version Hydra does not have.

### alt-svc hsts
Files that remember alternative servers and HTTPS-only hosts are not supported. To insist on HTTPS, use `--proto =https`.

### doh-url dns-servers dns-interface dns-ipv4-addr dns-ipv6-addr
Names are looked up by the system. To set an address yourself, use `--resolve`.

### preproxy
Two proxies in a row are not supported.

### abstract-unix-socket
Abstract sockets are not supported. `--unix-socket` works for those with a path.

### ipfs-gateway
IPFS addresses are not supported. Use the HTTPS address of a gateway.

### libcurl
Hydra does not write C source for a command. See [libhydra](libhydra/) for using it from C.

### xattr
The source address cannot be stored in the file's extended attributes.

## Tools

These are commands of their own. The name has to be the first word, and `hydra TOOL --help` explains each. To download from a host with such a name, write `http://formats/`.

#### hydra interactive {#interactive}

Opens a full-screen queue. Add, pause, resume, reorder and cancel downloads; `?` shows the keys. The queue is saved between runs.

```bash
hydra interactive https://example.com/a.iso https://example.com/b.iso
```

| Option | Meaning |
|---|---|
| `-b`, `--batch-file FILE` | Adds the URLs in a file, one on each line. `-` reads standard input |
| `-n`, `--max-active N` | Downloads this many files at once. The default is 2 |
| `--queue-file FILE` | Keeps the queue in this file |
| `--headless` | Works through the queue without a screen and prints a line for each event |

#### hydra checksum {#checksum-tool}

Shows the digests a server publishes for a file, from its headers, a `.sha256` file next to it or a `SHA256SUMS` list. The file is not downloaded.

```bash
hydra checksum --verify big.iso https://example.com/big.iso
```

| Option | Meaning |
|---|---|
| `--verify FILE` | Compares a local file with the published digest |
| `--json` | Prints JSON |
| `--no-sidecars` | Looks only at the response headers |
| `--download-if-needed` | Downloads the file and computes the digest when none is published |

#### hydra parity {#parity}

Protects a file you keep. `make` writes repair data, and `repair` uses it to fix damage without the server. Both need the manifest from `--emit-manifest`.

```bash
hydra parity make --manifest big.manifest --out big.parity big.iso
```

```bash
hydra parity repair --manifest big.manifest --parity-file big.parity big.iso
```

| Option | Meaning |
|---|---|
| `--manifest FILE` | The manifest of the file. Required |
| `--parity N` | With `make`: how many damaged chunks can be repaired. The default is 2 |
| `--out FILE` | With `make`: where to write the repair data. The default is the file's name with `.parity` |
| `--window BYTES` | With `make`: how much of each chunk to work on at a time. Smaller uses less memory |
| `--parity-file FILE` | With `repair`: where the repair data is |
| `--dry-run` | With `repair`: reports the damage and changes nothing |

#### hydra metalink {#metalink-tool}

Shows what a Metalink document offers and which mirrors Hydra would use. Nothing is downloaded. `--json` prints JSON.

```bash
hydra metalink https://example.com/big.iso.meta4
```

#### hydra formats {#formats}

Lists the file formats that `--sort-by-type` recognises.

```bash
hydra formats --category video
```

| Option | Meaning |
|---|---|
| `--category NAME` | Lists one category |
| `--what NAME` | Explains one format or file extension |
| `--json` | Prints JSON |

#### hydra completions {#completions}

Prints a completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell`. `--bin-name hya` makes one for the short name.

```bash
hydra completions zsh
```

#### hydra install-completions {#install-completions}

Writes the completion script to the place your shell reads. It finds out which shell you use when you do not name one.

```bash
hydra install-completions zsh --dry-run
```

| Option | Meaning |
|---|---|
| `--system` | Installs for all users. This usually needs administrator rights |
| `--dry-run` | Shows the place and the script, and writes nothing |
| `--bin-name NAME` | Completes this command name |

#### hydra compat-link {#compat-link}

Creates links named `wget` and `curl` that start Hydra in that mode, and tells you whether your shell will find them first.

```bash
hydra compat-link --dir ~/bin --name wget --dry-run
```

| Option | Meaning |
|---|---|
| `--dir DIR` | Where to put the links. The default is the folder Hydra is in |
| `--name NAME` | Which link to create. Can be repeated |
| `--force` | Replaces a file that is already there |
| `--dry-run` | Shows what would happen |

#### hydra bench {#bench}

Runs the measurements used to develop the engine. You do not need it for downloading.

```bash
hydra bench --which xval --reps 1
```

| Option | Meaning |
|---|---|
| `--which NAME` | `memprofile`, `xval`, `ticksweep`, `sizesweep` or `detectab` |
| `--reps N` | Repetitions. The default is 3 |
| `--real` | Downloads real files from the network |
