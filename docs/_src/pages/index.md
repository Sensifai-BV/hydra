---
title: Hydra: high-performance multi-source download engine
description: Hydra is a fast, resilient, multi-source file retriever and download engine. A high-performance alternative to aria2, axel, wget and curl, with an embeddable library.
---
<canvas id="hydra" aria-hidden="true"></canvas>
<script src="assets/hydra.js" defer></script>

<div class="hero">

# No range is final.<br>No connection waits.

Hydra is a fast, resilient, multi-source file retriever and download engine: a high-performance alternative to aria2, axel, wget and curl. It downloads over many connections and mirrors at once, and moves work between them until the last byte.

<div class="tabs">
<div title="curl">

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

</div>
<div title="wget">

```bash
wget -qO- https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

</div>
<div title="PowerShell">

```powershell
irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.ps1 | iex
```

</div>
<div title="Homebrew">

```bash
brew install ja7ad/tap/hydra-cli
```

</div>
</div>

Packages for Ubuntu, Fedora and Arch Linux, and building from source, are on the [install page](install.html).

</div>

<div class="features">
<section>

## Fast

<div>
<div>

### No range is final

A file is divided among connections, and the division can change at any moment. When one connection falls behind, the end of its part is given to a faster one.

</div>
<div>

### No connection waits

The request for more work goes out before a fast connection runs dry. Its round trip is hidden behind data that is still arriving, so the line stays full.

</div>
</div>
</section>
<section>

## Resilient

<div>
<div>

### Slow connections found early

Each connection is compared with its own past speed. One that slows down or goes silent loses its work to the others, long before a timeout.

</div>
<div>

### Resume that checks first

An interrupted download continues where it stopped. The size and `ETag` are compared before that, so two versions of a file are never joined.

</div>
<div>

### Verify and repair

Check a download against SHA-256, SHA-512, SHA-1 or MD5. Chunk digests limit a refetch to the damaged part, and Reed–Solomon parity repairs a file without the server.

</div>
<div>

### Memory stays flat

Every part is written straight to its place in the file. Memory use does not grow with the size of the download.

</div>
</div>
</section>
<section>

## Multi-source

<div>
<div>

### Many mirrors, one file

Ranges come from several mirrors at the same time, and faster mirrors do more. One that serves a different version of the file is dropped.

</div>
<div>

### Metalink

Give Hydra a Metalink file and it knows every mirror, the size and the digest before it starts. Version 3 and version 4 files both work.

</div>
</div>
</section>
<section>

## Easy to use

<div>
<div>

### Connections chosen for you

Hydra opens a few connections when a file is large enough and the server allows ranges. If the server refuses some of them, the others carry on.

</div>
<div>

### Protocols and proxies

HTTP/1.1, HTTPS, FTP and `file://`, over IPv4 and IPv6. Proxies can be HTTP, SOCKS4, SOCKS4a or SOCKS5.

</div>
</div>
</section>
</div>

<div class="more">

See [all features](features.html).

</div>

<div class="split">
<div>

## One command, full speed

Give Hydra a link and it does the rest: it opens several connections, keeps every one of them busy, and writes each part straight to its place. Add mirrors and it downloads from all of them.

The options are the ones you already know, such as `-L`, `-O` and `-H`, and there is a wget mode for existing scripts.

The [CLI guide](cli.html) explains every option with an example.

</div>
<div>

```bash
hydra -LO https://example.com/big.iso
hydra --connections 8 -O https://example.com/big.iso
hydra --mirrors -o big.iso \
  https://a.example/big.iso https://b.example/big.iso
hydra --checksum sha256:… -O https://example.com/big.iso
hydra --metalink https://example.com/big.iso.meta4
hydra -C - -O https://example.com/big.iso
hydra -fsSL https://get.docker.com -o install-docker.sh
```

</div>
</div>

<div class="split">
<div>

## An engine for your programs

The engine is also a library with a stable C interface, under the MIT or Apache 2.0 license. Programs in C, C++, Go, Swift, Kotlin, Dart, C# or Python can use it, on desktop and on mobile.

Start with [the libhydra guide](libhydra/).

</div>
<div>

```c
#include "hydra.h"

hydra_engine_t *engine = hydra_engine_create(NULL);

const char *urls[] = { "https://example.com/big.iso" };
hydra_job_config_t job;
HYDRA_JOB_CONFIG_INIT(&job);
job.urls = urls;
job.url_count = 1;
job.output_path = "big.iso";

hydra_job_id_t id;
hydra_job_create(engine, &job, &id);
hydra_job_start(engine, id);
```

</div>
</div>

## Documentation

- [Install](install.html): scripts, packages, source, and how to remove it
- [CLI guide](cli.html): everyday use, and every option with an example
- [Manual](manual.html): the `hydra(1)` man page
- [libhydra](libhydra/): the C interface, platform guides and language bindings

Hydra is open source. Questions and bug reports are welcome on [GitHub](https://github.com/Sensifai-BV/hydra/issues).
