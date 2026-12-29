# The version is rendered in by scripts/render-rpm-spec.sh, which takes it from
# [workspace.package] in Cargo.toml (or from the release tag). It cannot be left
# to `rpmbuild --define _version ...`: Copr imports this spec and the tarball
# into dist-git and re-runs `rpmbuild -bs` in mock without our defines, so a spec
# that carried no version of its own fell back to a stale built-in default and
# looked for a tarball that was never built ("Bad file: hydra-<old>.tar.gz").
#
# Build from a rendered copy, not from this file directly:
#   scripts/render-rpm-spec.sh > /tmp/rpmbuild/SPECS/hydra.spec
%global _version @HYDRA_VERSION@

# Not "hydra": Fedora already ships a binary package by that name (THC-Hydra,
# the login cracker) at version 9.x, so a Copr package of the same name loses
# every version comparison and `dnf install hydra` silently installs the
# cracker instead. Source0 and %%autosetup stay on the upstream tarball name,
# hydra-%%{version}.tar.gz, which is what the release workflow produces.
Name:           hydra-cli
Version:        %{_version}
Release:        1%{?dist}
Summary:        Transfer files with curl's options, large ones over many connections

License:        GPL-3.0-or-later
URL:            https://github.com/Sensifai-BV/hydra
Source0:        https://github.com/Sensifai-BV/hydra/archive/v%{version}/hydra-%{version}.tar.gz

# All three ship /usr/bin/hydra.
Conflicts:      hydra
Conflicts:      hydra-download-manager

BuildRequires:  cargo
BuildRequires:  rust >= 1.75
BuildRequires:  gcc

%description
hydra takes curl's command line and sends curl's requests. A large file is
fetched over several connections, and from several mirrors at once when more
than one URL is given; work left on a slow connection moves to a fast one.

The command is also installed as "hya", because "hydra" is the name of the
THC-Hydra login tool as well. This package has nothing to do with that one.

%prep
%autosetup -n hydra-%{version}

%build
cargo build --release --locked -p hya-cli

%install
rm -rf %{buildroot}
scripts/stage-cli.sh target/release/hydra %{buildroot}%{_prefix}
rm -rf %{buildroot}%{_datadir}/licenses

%files
%license LICENSE LICENSING.md
%doc README.md THIRD-PARTY-NOTICES.md
%{_bindir}/hydra
%{_bindir}/hya
%{_mandir}/man1/hydra*.1*
%{_mandir}/man1/hya.1*
%{_datadir}/bash-completion/completions/*
%{_datadir}/zsh/site-functions/*
%{_datadir}/fish/vendor_completions.d/*

%changelog
* Tue Dec 29 2026 Javad Rajabzadeh <ja7ad@live.com> - %{_version}-1
- Package the command-line client only, as hydra-cli
