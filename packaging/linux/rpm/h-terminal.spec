Name:           h-terminal-rust
Version:        3.1.0
Release:        1%{?dist}
Summary:        Arabic-first GPU-accelerated terminal emulator written in Rust
License:        MIT
URL:            https://github.com/asydalwr/H-TerminalRust
Source0:        %{url}/archive/v%{version}.tar.gz

BuildRequires:  cargo rust >= 1.80 pkgconfig
BuildRequires:  libxkbcommon-devel wayland-devel libxcb-devel
BuildRequires:  fontconfig-devel freetype-devel desktop-file-utils
Requires:       fontconfig freetype libxkbcommon

%description
H-TerminalRust is a memory-safe, pure Rust terminal emulator built with winit,
wgpu, cosmic-text, unicode-bidi, and portable-pty featuring first-class Arabic
RTL rendering and logical Unicode buffer preservation. No .NET runtime required.

%prep
%autosetup -n H-TerminalRust-%{version}

%build
cargo build --release --locked --bin h-terminal

%install
install -Dm755 target/release/h-terminal %{buildroot}%{_bindir}/h-terminal-rust
install -Dm644 installer/linux/h-terminal-rust.desktop %{buildroot}%{_datadir}/applications/h-terminal-rust.desktop
install -Dm644 packaging/linux/io.github.hayderfuad.HTerminalRust.metainfo.xml %{buildroot}%{_datadir}/metainfo/io.github.hayderfuad.HTerminalRust.metainfo.xml
install -Dm644 packaging/linux/h-terminal.1 %{buildroot}%{_mandir}/man1/h-terminal-rust.1
for sz in 16 32 48 64 128 256; do
  install -Dm644 assets/branding/icons/h-terminal-${sz}.png %{buildroot}%{_datadir}/icons/hicolor/${sz}x${sz}/apps/h-terminal-rust.png
done
desktop-file-validate %{buildroot}%{_datadir}/applications/h-terminal-rust.desktop

%files
%license LICENSE THIRD_PARTY_NOTICES.md
%doc README.md README_AR.md SECURITY.md CHANGELOG.md
%{_bindir}/h-terminal-rust
%{_datadir}/applications/h-terminal-rust.desktop
%{_datadir}/metainfo/io.github.hayderfuad.HTerminalRust.metainfo.xml
%{_mandir}/man1/h-terminal-rust.1*
%{_datadir}/icons/hicolor/*/apps/h-terminal-rust.png

%changelog
* Tue Dec 29 2026 Hayder Fuad - 3.1.0-1
- Finalized 7-crate Rust workspace with Arabic RTL suite and packaging templates.
